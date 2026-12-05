//! Import an addon list ([`crate::export`]) into an installation: first a
//! [`Plan`] the user looks at before anything is downloaded, then [`run`],
//! which installs each entry from its own source through the same steps as
//! an install from search ([`updater::latest_new`] →
//! [`updater::prepare_release`] → [`updater::install_prepared`]): downloads
//! only from `download::ALLOWED_HOSTS`, every zip inspected before it is
//! unpacked, every swap undone on failure.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{mpsc, Mutex, Semaphore};
use tokio::task::JoinSet;

use crate::addon::{Flavor, InstalledAddon};
use crate::checker::MAX_CONCURRENCY;
use crate::download::Progress;
use crate::export::{Entry, Parsed, Rejected};
use crate::http::Http;
use crate::manifest::{Manifest, SourceOverride};
use crate::sources::{Credentials, SourceRef};
use crate::updater::{self, Prepared, Target};

/// What the import does with one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Its folder is in `AddOns` already (or disabled there): left alone.
    Present,
    /// Downloaded from this source and installed.
    Install(SourceRef),
    /// Only on CurseForge, and this PC has no CurseForge key.
    NeedsKey,
    /// Nothing to download from: a site with no API (Zygor), or no known
    /// source at all. The user installs it by hand, from this page when
    /// there is one.
    ByHand(Option<String>),
}

impl Step {
    /// Short label for the plan's rows.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Present => "Already installed",
            Self::Install(_) => "To install",
            Self::NeedsKey => "Needs a key",
            Self::ByHand(_) => "Install by hand",
        }
    }
}

/// One entry of the list and what will happen to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The entry as read.
    pub entry: Entry,
    /// What the import does with it.
    pub step: Step,
    /// Members it would install, with the source each comes from when the
    /// head's zip does not ship them: their own, or the head's (asked for
    /// the member's own file). Members already here are left out.
    pub members: Vec<(String, Option<SourceRef>)>,
}

/// How many entries of a plan fall in each case.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// [`Step::Install`].
    pub install: usize,
    /// [`Step::ByHand`] and [`Step::NeedsKey`].
    pub by_hand: usize,
    /// [`Step::Present`].
    pub present: usize,
    /// Entries left out of the file.
    pub rejected: usize,
}

/// What importing a list into one installation would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The game the list was made from, when it says.
    pub game: Option<Flavor>,
    /// One item per entry, in the list's order.
    pub items: Vec<Item>,
    /// What the file had that could not be used.
    pub rejected: Vec<Rejected>,
    /// The overrides the list carries.
    pub overrides: BTreeMap<String, SourceOverride>,
}

impl Plan {
    /// Plan `parsed` against the addons on disk (`installed`, one scanned
    /// installation, disabled ones included) and the keys of this PC.
    pub fn new(parsed: Parsed, installed: &[InstalledAddon], creds: &Credentials) -> Self {
        let here: HashSet<String> = installed.iter().map(|a| a.folder.to_lowercase()).collect();
        let is_here = |f: &str| here.contains(&f.to_lowercase());
        let items = parsed
            .list
            .addons
            .into_iter()
            .map(|entry| {
                let step = if is_here(&entry.folder) {
                    Step::Present
                } else {
                    step_for(&entry.sources, creds)
                };
                let members = match &step {
                    Step::Install(_) => entry
                        .members
                        .iter()
                        .filter(|m| !is_here(&m.folder))
                        .filter_map(|m| {
                            if m.sources.is_empty() {
                                return Some((m.folder.clone(), None));
                            }
                            match step_for(&m.sources, creds) {
                                Step::Install(s) => Some((m.folder.clone(), Some(s))),
                                _ => None,
                            }
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                Item { entry, step, members }
            })
            .collect();
        Self {
            game: parsed.list.game,
            items,
            rejected: parsed.rejected,
            overrides: parsed.list.overrides,
        }
    }

    /// How many entries fall in each case.
    pub fn counts(&self) -> Counts {
        let mut c = Counts {
            rejected: self.rejected.len(),
            ..Counts::default()
        };
        for item in &self.items {
            match item.step {
                Step::Install(_) => c.install += 1,
                Step::NeedsKey | Step::ByHand(_) => c.by_hand += 1,
                Step::Present => c.present += 1,
            }
        }
        c
    }

    /// The game the list was made from, when it is not `flavor`: its addons
    /// may not load here, and an install refuses a zip for another game.
    pub fn other_game(&self, flavor: Flavor) -> Option<Flavor> {
        self.game.filter(|g| *g != flavor)
    }

    /// What [`run`] installs.
    pub fn jobs(&self) -> Vec<Job> {
        self.items
            .iter()
            .filter_map(|item| match &item.step {
                Step::Install(source) => Some(Job {
                    folder: item.entry.folder.clone(),
                    name: item.entry.name.clone(),
                    source: source.clone(),
                    members: item.members.clone(),
                }),
                _ => None,
            })
            .collect()
    }

    /// The list's overrides `manifest` has none for: what to add to this
    /// PC's `tocsin.toml`. One the user already wrote here wins.
    pub fn new_overrides(&self, manifest: &Manifest) -> BTreeMap<String, SourceOverride> {
        self.overrides
            .iter()
            .filter(|(folder, _)| !manifest.overrides.contains_key(*folder))
            .map(|(f, o)| (f.clone(), o.clone()))
            .collect()
    }
}

/// The first source an app can download from with the keys at hand; else
/// why not: a CurseForge source without a key, or only a page to visit.
fn step_for(sources: &[SourceRef], creds: &Credentials) -> Step {
    let downloadable = |s: &SourceRef| !matches!(s, SourceRef::Manual { .. });
    if let Some(s) = sources.iter().find(|s| downloadable(s) && s.is_usable(creds)) {
        return Step::Install(s.clone());
    }
    if sources.iter().any(downloadable) {
        return Step::NeedsKey;
    }
    Step::ByHand(sources.first().map(SourceRef::web_url))
}

/// One family to install: the head, then the members its zip did not ship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// The head's folder: the key of its install record.
    pub folder: String,
    /// Display name, for messages.
    pub name: String,
    /// Where the head comes from.
    pub source: SourceRef,
    /// Members to install when the head's zip does not ship them, with
    /// their own source (`None`: the head's).
    pub members: Vec<(String, Option<SourceRef>)>,
}

/// Where an import goes.
#[derive(Debug, Clone)]
pub struct Destination {
    /// The `AddOns` folder.
    pub addons_dir: PathBuf,
    /// Its game flavor.
    pub flavor: Flavor,
    /// Its build, when known.
    pub client_interface: Option<u32>,
}

/// How one job ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Installed: the folders now in `AddOns`.
    Installed(Vec<String>),
    /// Another addon of the import shipped it meanwhile.
    CameWithAnother,
    /// Not installed, and why (for the user).
    Failed(String),
}

impl Outcome {
    /// Short label for the plan's rows once the import ran.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Installed(_) => "Installed",
            Self::CameWithAnother => "Already installed",
            Self::Failed(_) => "Failed",
        }
    }
}

/// What [`run`] says about one job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The job's folder.
    pub folder: String,
    /// How the head went.
    pub outcome: Outcome,
    /// Members that could not be installed, and why.
    pub missing: Vec<(String, String)>,
}

/// How a whole import went, from its reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// Entries installed.
    pub installed: usize,
    /// Entries and members that could not be installed.
    pub failed: usize,
    /// Every folder the import put in `AddOns`: what to check afterwards.
    pub folders: Vec<String>,
}

impl Tally {
    /// Count `reports`.
    pub fn of<'a>(reports: impl IntoIterator<Item = &'a Report>) -> Self {
        let mut t = Self::default();
        for r in reports {
            match &r.outcome {
                Outcome::Installed(folders) => {
                    t.installed += 1;
                    t.folders.extend(folders.iter().cloned());
                }
                Outcome::Failed(_) => t.failed += 1,
                Outcome::CameWithAnother => {}
            }
            t.failed += r.missing.len();
        }
        t
    }
}

/// Folders this import installed so far, lowercase, behind the lock that
/// also makes installs one at a time: two unpacks at once would race on
/// the install log and the staging folder.
type Installed = Arc<Mutex<HashSet<String>>>;

/// Install `jobs` at `dest`: [`MAX_CONCURRENCY`] downloads at a time, one
/// unpack at a time, handing each [`Report`] over when its job ends. The
/// channel closes after the last one; dropping the receiver cancels the
/// jobs still waiting.
///
/// A zip that would replace folders already in `AddOns` before the import
/// started is not installed: the import cannot ask, so it reports them and
/// the user installs that addon from search, where they are asked. Folders
/// an earlier job of the same import installed may be replaced (a library
/// two addons ship), as in any install: they go to the backup.
///
/// The jobs are spawned on the Tokio runtime polling this future: await it
/// from inside a task, never from a GUI's update function.
pub async fn run(
    http: &Http,
    creds: &Credentials,
    dest: Destination,
    jobs: Vec<Job>,
) -> mpsc::UnboundedReceiver<Report> {
    let creds = Arc::new(creds.clone());
    let dest = Arc::new(dest);
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENCY));
    let installed: Installed = Arc::default();
    let mut set = JoinSet::new();
    let mut folder_of = std::collections::HashMap::new();
    for job in jobs {
        let (http, creds, dest) = (http.clone(), Arc::clone(&creds), Arc::clone(&dest));
        let (sem, installed) = (Arc::clone(&sem), Arc::clone(&installed));
        let folder = job.folder.clone();
        let task = set.spawn(async move {
            let _permit = sem.acquire_owned().await.expect("semaphore closed");
            run_job(&http, &creds, &dest, &installed, job).await
        });
        folder_of.insert(task.id(), folder);
    }
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(joined) = set.join_next().await {
            let report = match joined {
                Ok(report) => report,
                Err(e) => match folder_of.remove(&e.id()) {
                    Some(folder) => Report {
                        folder,
                        outcome: Outcome::Failed(e.to_string()),
                        missing: Vec::new(),
                    },
                    None => continue,
                },
            };
            if tx.send(report).is_err() {
                // Nobody listens any more: dropping the set aborts the rest.
                return;
            }
        }
    });
    rx
}

/// The head, then each member its zip did not ship.
async fn run_job(
    http: &Http,
    creds: &Credentials,
    dest: &Destination,
    installed: &Installed,
    job: Job,
) -> Report {
    let mut report = Report {
        folder: job.folder.clone(),
        outcome: Outcome::CameWithAnother,
        missing: Vec::new(),
    };
    if installed.lock().await.contains(&job.folder.to_lowercase()) {
        return report;
    }
    report.outcome = match install_one(http, creds, dest, installed, &job.folder, &job.source, None).await {
        Ok(folders) => Outcome::Installed(folders),
        Err(e) => {
            return Report {
                outcome: Outcome::Failed(e),
                ..report
            }
        }
    };
    for (member, own) in &job.members {
        if installed.lock().await.contains(&member.to_lowercase()) {
            continue;
        }
        let source = own.as_ref().unwrap_or(&job.source);
        // Asked under the member's name: a GitHub release with one asset per
        // folder (Routine's) serves the member's own zip.
        let needs = own.is_none().then_some(member.as_str());
        if let Err(e) = install_one(http, creds, dest, installed, member, source, needs).await {
            report.missing.push((member.clone(), e));
        }
    }
    report
}

/// Resolve, download and install one zip keyed by `key`. With `needs`, the
/// zip must ship that folder: CurseForge and WoWInterface ignore which
/// folder was asked for and may serve the head's zip again.
async fn install_one(
    http: &Http,
    creds: &Credentials,
    dest: &Destination,
    installed: &Installed,
    key: &str,
    source: &SourceRef,
    needs: Option<&str>,
) -> Result<Vec<String>, String> {
    let target = Target {
        addons_dir: &dest.addons_dir,
        key,
        flavor: dest.flavor,
        client_interface: dest.client_interface,
        replacing_version: None,
    };
    let release = updater::latest_new(http, creds, &target, source)
        .await
        .map_err(|e| e.to_string())?;
    let prepared = updater::prepare_release(http, &target, source, release, &Progress::new())
        .await
        .map_err(|e| e.to_string())?;
    if needs.is_some_and(|f| !prepared.ships(f)) {
        discard(prepared).await;
        return Err(format!("the release from {} does not ship it", source.provider()));
    }
    // One unpack at a time; the conflicts are looked at again under the
    // lock, as another job may have installed folders since the download.
    let mut ours = installed.lock().await;
    let blocked = foreign_conflicts(&dest.addons_dir, &prepared, &ours).await;
    if !blocked.is_empty() {
        drop(ours);
        discard(prepared).await;
        return Err(format!(
            "it would replace {} you already have; install it from Get addons",
            blocked.join(", ")
        ));
    }
    let outcome = updater::install_prepared(&target, source, &prepared)
        .await
        .map_err(|e| e.to_string())?;
    ours.extend(outcome.installed.iter().map(|f| f.to_lowercase()));
    Ok(outcome.installed)
}

/// The folders of `prepared` already on disk that this import did not put
/// there.
async fn foreign_conflicts(
    addons_dir: &std::path::Path,
    prepared: &Prepared,
    ours: &HashSet<String>,
) -> Vec<String> {
    let dir = addons_dir.to_path_buf();
    let folders = prepared.folders.clone();
    let on_disk = tokio::task::spawn_blocking(move || updater::conflicts(&dir, &folders))
        .await
        .unwrap_or_default();
    not_ours(on_disk, ours)
}

/// Those of `on_disk` this import did not install.
fn not_ours(on_disk: Vec<String>, ours: &HashSet<String>) -> Vec<String> {
    on_disk
        .into_iter()
        .filter(|f| !ours.contains(&f.to_lowercase()))
        .collect()
}

async fn discard(prepared: Prepared) {
    let _ = tokio::task::spawn_blocking(move || updater::discard(&prepared)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{self, tests::library, tests::manifest};

    fn creds(curseforge: bool) -> Credentials {
        Credentials {
            curseforge: curseforge.then(|| "key".to_string()),
            ..Credentials::default()
        }
    }

    /// The list of the Routine / Zygor PC, plus an addon only on CurseForge.
    fn exported() -> Parsed {
        let tmp = tempfile::tempdir().unwrap();
        let mut list = export::build(&library(tmp.path()), &manifest(), Flavor::Retail);
        list.addons.push(Entry {
            folder: "Details".into(),
            name: "Details! Damage Meter".into(),
            version: Some("#Details.20261104.15400.172-1-gcec582c".into()),
            sources: vec![SourceRef::CurseForge { id: 61284 }],
            members: Vec::new(),
        });
        export::parse(&export::to_text(&list).unwrap()).unwrap()
    }

    #[test]
    fn a_fresh_pc_installs_what_it_can_and_names_the_rest() {
        let plan = Plan::new(exported(), &[], &creds(false));
        let steps: Vec<(&str, &Step)> = plan
            .items
            .iter()
            .map(|i| (i.entry.folder.as_str(), &i.step))
            .collect();
        assert_eq!(
            steps,
            [
                (
                    "Routine",
                    &Step::Install(SourceRef::Github {
                        owner: "LoyalFTW".into(),
                        repo: "Midnight-Routine".into(),
                        tag_prefix: None,
                    })
                ),
                (
                    "ZygorGuidesViewer",
                    &Step::ByHand(Some("https://zygorguides.com/".into()))
                ),
                ("Details", &Step::NeedsKey),
            ]
        );
        // RoutineData comes from Routine's release, asked for by its name.
        assert_eq!(plan.items[0].members, vec![("RoutineData".to_string(), None)]);
        assert_eq!(
            plan.counts(),
            Counts {
                install: 1,
                by_hand: 2,
                present: 0,
                rejected: 0
            }
        );
        let jobs = plan.jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].folder, "Routine");
    }

    #[test]
    fn a_curseforge_key_makes_it_installable() {
        let plan = Plan::new(exported(), &[], &creds(true));
        assert_eq!(
            plan.items[2].step,
            Step::Install(SourceRef::CurseForge { id: 61284 })
        );
        assert_eq!(plan.counts().install, 2);
    }

    #[test]
    fn what_is_installed_already_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        // This PC has Routine (any case) but not RoutineData.
        let here: Vec<InstalledAddon> = library(tmp.path())
            .into_iter()
            .filter(|a| a.folder == "Routine")
            .collect();
        let plan = Plan::new(exported(), &here, &creds(false));
        assert_eq!(plan.items[0].step, Step::Present);
        assert!(plan.items[0].members.is_empty());
        assert!(plan.jobs().is_empty());
        assert_eq!(plan.counts().present, 1);
    }

    #[test]
    fn a_member_published_elsewhere_keeps_its_own_source() {
        // A third-party HandyNotes plugin, in HandyNotes' family.
        let text = r#"
format = 1
[[addon]]
folder = "HandyNotes"
sources = [{ type = "wowinterface", id = 11190 }]
members = [
  { folder = "HandyNotes_Argus", sources = [{ type = "curseforge", id = 271633 }] },
  { folder = "HandyNotes_Lorewalkers", sources = [{ type = "wowinterface", id = 23000 }] },
]
"#;
        let plan = Plan::new(export::parse(text).unwrap(), &[], &creds(false));
        // Without a key the CurseForge plugin cannot come along.
        assert_eq!(
            plan.items[0].members,
            vec![(
                "HandyNotes_Lorewalkers".to_string(),
                Some(SourceRef::WowInterface { id: 23000 })
            )]
        );
    }

    #[test]
    fn the_list_of_another_game_is_said() {
        let plan = Plan::new(exported(), &[], &creds(false));
        assert_eq!(plan.other_game(Flavor::Retail), None);
        assert_eq!(plan.other_game(Flavor::Vanilla), Some(Flavor::Retail));
    }

    #[test]
    fn an_override_written_here_wins() {
        let plan = Plan::new(exported(), &[], &creds(false));
        assert_eq!(
            plan.new_overrides(&Manifest::default())
                .keys()
                .collect::<Vec<_>>(),
            ["ZygorGuidesViewer"]
        );
        assert!(plan.new_overrides(&manifest()).is_empty());
    }

    #[test]
    fn a_tally_counts_entries_and_missing_members() {
        let reports = [
            Report {
                folder: "Routine".into(),
                outcome: Outcome::Installed(vec!["Routine".into()]),
                missing: vec![(
                    "RoutineData".into(),
                    "the release from GitHub does not ship it".into(),
                )],
            },
            Report {
                folder: "Details".into(),
                outcome: Outcome::Failed("no release found".into()),
                missing: Vec::new(),
            },
            Report {
                folder: "!BugGrabber".into(),
                outcome: Outcome::CameWithAnother,
                missing: Vec::new(),
            },
        ];
        assert_eq!(
            Tally::of(&reports),
            Tally {
                installed: 1,
                failed: 2,
                folders: vec!["Routine".into()],
            }
        );
    }

    #[test]
    fn only_folders_from_before_the_import_block_an_install() {
        let ours: HashSet<String> = ["!buggrabber".to_string()].into();
        let on_disk = vec!["!BugGrabber".to_string(), "Ace3".to_string()];
        assert_eq!(not_ours(on_disk, &ours), ["Ace3"]);
    }
}
