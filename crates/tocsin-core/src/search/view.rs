//! Sort and narrow the results of a search, over what was fetched: at most
//! [`PER_PROVIDER`](super::PER_PROVIDER) hits per site, merged. "Most
//! downloaded" orders those, not a site's whole catalog; nothing here asks
//! a provider anything.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::{Found, Hit, Popularity};
use crate::sources::SourceRef;

/// A site search asks, as the source filter names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Site {
    /// CurseForge (searched only with a key).
    CurseForge,
    /// WoWInterface, from its catalog.
    WowInterface,
    /// Tukui.
    Tukui,
    /// GitHub repositories.
    Github,
}

impl Site {
    /// The site a source belongs to; `None` for a manual link, which search
    /// never returns.
    pub fn of(source: &SourceRef) -> Option<Self> {
        match source {
            SourceRef::CurseForge { .. } | SourceRef::CurseForgeSlug { .. } => Some(Self::CurseForge),
            SourceRef::WowInterface { .. } => Some(Self::WowInterface),
            SourceRef::Tukui { .. } => Some(Self::Tukui),
            SourceRef::Github { .. } => Some(Self::Github),
            SourceRef::Manual { .. } => None,
        }
    }

    /// The name shown, the same as [`SourceRef::provider`].
    pub fn label(self) -> &'static str {
        match self {
            Self::CurseForge => "CurseForge",
            Self::WowInterface => "WoWInterface",
            Self::Tukui => "Tukui",
            Self::Github => "GitHub",
        }
    }
}

/// The order results are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// As [`merge`](super::merge) placed them.
    #[default]
    Relevance,
    /// Most downloads first ([`downloads_of`]).
    Downloads,
    /// Most GitHub stars first ([`stars_of`]).
    Stars,
}

/// How the user arranged the results: one sort, and the sites to show
/// (none chosen shows every site).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchView {
    /// The order chosen.
    pub sort: Sort,
    sites: BTreeSet<Site>,
}

impl SearchView {
    /// The sites chosen; empty when every site is shown.
    pub fn sites(&self) -> &BTreeSet<Site> {
        &self.sites
    }

    /// Choose `site` too, or drop it when it was chosen.
    pub fn toggle(&mut self, site: Site) {
        if !self.sites.remove(&site) {
            self.sites.insert(site);
        }
    }

    /// Show every site again.
    pub fn all_sites(&mut self) {
        self.sites.clear();
    }

    /// Whether `found` is shown under the site filter: one of its hits is
    /// from a chosen site. Details! is offered by CurseForge, WoWInterface
    /// and GitHub, and "GitHub" keeps it.
    pub fn passes(&self, found: &Found) -> bool {
        self.sites.is_empty() || found.hits.iter().any(|h| self.chose(&h.source))
    }

    /// Indices into `results` of those to show, in order: those `keep`
    /// accepts (the "confirmed for this game" chip) and the site filter
    /// passes, sorted by [`Self::sort`]. The sort is stable, so ties keep
    /// the merge order, and entries with no value for it (stars of a
    /// CurseForge-only addon) go last in that order too.
    pub fn order(&self, results: &[Found], keep: impl Fn(&Found) -> bool) -> Vec<usize> {
        let mut shown: Vec<usize> = (0..results.len())
            .filter(|&i| keep(&results[i]) && self.passes(&results[i]))
            .collect();
        let value: fn(&Found) -> Option<u64> = match self.sort {
            Sort::Relevance => return shown,
            Sort::Downloads => downloads_of,
            Sort::Stars => stars_of,
        };
        // `None` sorts below any `Some`, so reversed it comes last.
        shown.sort_by_key(|&i| Reverse(value(&results[i])));
        shown
    }

    /// The hits of `found` with those from chosen sites first, each group
    /// in its own order: the line the user filtered for leads its row.
    pub fn hits<'a>(&self, found: &'a Found) -> Vec<&'a Hit> {
        let mut hits: Vec<&Hit> = found.hits.iter().collect();
        hits.sort_by_key(|h| !self.chose(&h.source));
        hits
    }

    /// Which of `sources` (an addon page's, usable ones first) to show
    /// first: the first from a chosen site, so its Install is the one the
    /// user filtered for; else the first.
    pub fn preferred(&self, sources: &[SourceRef]) -> usize {
        sources.iter().position(|s| self.chose(s)).unwrap_or(0)
    }

    fn chose(&self, source: &SourceRef) -> bool {
        Site::of(source).is_some_and(|s| self.sites.contains(&s))
    }
}

/// Downloads of an entry: the highest any of its catalogs reports. Counts
/// from different sites are not comparable (CurseForge counts its app's
/// updates, WoWInterface only its own downloads), so a sum would mostly
/// measure how many sites list the addon.
pub fn downloads_of(found: &Found) -> Option<u64> {
    found
        .hits
        .iter()
        .filter_map(|h| match h.popularity {
            Some(Popularity::Downloads(n)) => Some(n),
            _ => None,
        })
        .max()
}

/// Stars of an entry's GitHub repository, when it has one.
pub fn stars_of(found: &Found) -> Option<u64> {
    found
        .hits
        .iter()
        .filter_map(|h| match h.popularity {
            Some(Popularity::Stars(n)) => Some(n),
            _ => None,
        })
        .max()
}

/// The sites any of `results` comes from, in [`Site`] order: the source
/// filter offers only those.
pub fn sites_in(results: &[Found]) -> Vec<Site> {
    results
        .iter()
        .flat_map(|f| &f.hits)
        .filter_map(|h| Site::of(&h.source))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Whether any of `results` reports downloads, so sorting by them does
/// something.
pub fn has_downloads(results: &[Found]) -> bool {
    results.iter().any(|f| downloads_of(f).is_some())
}

/// Whether any of `results` has GitHub stars, so sorting by them does
/// something.
pub fn has_stars(results: &[Found]) -> bool {
    results.iter().any(|f| stars_of(f).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addon::Compat;

    fn hit(source: SourceRef, name: &str, popularity: Option<Popularity>) -> Hit {
        Hit {
            source,
            name: name.into(),
            summary: String::new(),
            authors: Vec::new(),
            popularity,
            url: String::new(),
            repo: None,
            folders: Vec::new(),
            updated: None,
            icon: None,
            site_only: false,
            compat: Compat::Unknown,
        }
    }

    fn cf(id: u64, name: &str, downloads: u64) -> Hit {
        hit(
            SourceRef::CurseForge { id },
            name,
            Some(Popularity::Downloads(downloads)),
        )
    }

    fn wowi(id: u64, name: &str, downloads: u64) -> Hit {
        hit(
            SourceRef::WowInterface { id },
            name,
            Some(Popularity::Downloads(downloads)),
        )
    }

    fn gh(owner: &str, repo: &str, stars: u64) -> Hit {
        let source = SourceRef::Github {
            owner: owner.into(),
            repo: repo.into(),
            tag_prefix: None,
        };
        hit(source, repo, Some(Popularity::Stars(stars)))
    }

    /// What searching "details" returns, merged: Details! on three sites,
    /// a CurseForge-only plugin, then the GitHub-only forks and namesakes.
    fn details() -> Vec<Found> {
        let one = |h: Hit| Found { hits: vec![h] };
        vec![
            Found {
                hits: vec![
                    cf(61284, "Details! Damage Meter", 312_000_000),
                    wowi(23056, "Details! Damage Meter", 1_900_000),
                    gh("Tercioo", "Details-Damage-Meter", 310),
                ],
            },
            one(cf(99, "Details! Streamer", 2_400_000)),
            one(wowi(25000, "Details! TinyThreat", 2_400_000)),
            one(gh("Bunny67", "Details-WotLK", 128)),
            one(gh("coatless-quarto", "details", 128)),
            one(hit(
                SourceRef::Github {
                    owner: "someone".into(),
                    repo: "Details-Classic".into(),
                    tag_prefix: None,
                },
                "Details-Classic",
                None,
            )),
        ]
    }

    fn names(results: &[Found], order: &[usize]) -> Vec<String> {
        order
            .iter()
            .map(|&i| results[i].primary().source.provider().to_string() + " " + &results[i].primary().name)
            .collect()
    }

    #[test]
    fn the_default_view_shows_the_merge_order() {
        let r = details();
        assert_eq!(SearchView::default().order(&r, |_| true), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn most_downloaded_takes_each_entrys_best_catalog() {
        let r = details();
        let view = SearchView {
            sort: Sort::Downloads,
            ..SearchView::default()
        };
        // 312M from CurseForge, not 312M + 1.9M. The two 2.4M entries tie
        // and keep their merge order; the GitHub-only ones have no
        // downloads and follow in theirs.
        assert_eq!(view.order(&r, |_| true), [0, 1, 2, 3, 4, 5]);
        assert_eq!(downloads_of(&r[0]), Some(312_000_000));
        // Listed on two sites is no reason to rank higher: 3M + 2M loses to
        // 4M on one site.
        let r = vec![
            Found {
                hits: vec![cf(1, "Bagnon", 3_000_000), wowi(4459, "Bagnon", 2_000_000)],
            },
            Found {
                hits: vec![cf(2, "AdiBags", 4_000_000)],
            },
        ];
        assert_eq!(view.order(&r, |_| true), [1, 0]);
    }

    #[test]
    fn most_stars_puts_entries_without_a_repository_last() {
        let r = details();
        let view = SearchView {
            sort: Sort::Stars,
            ..SearchView::default()
        };
        let order = view.order(&r, |_| true);
        assert_eq!(
            names(&r, &order),
            [
                "CurseForge Details! Damage Meter", // 310 stars, from its GitHub hit
                "GitHub Details-WotLK",             // 128, before its tie
                "GitHub details",                   // 128
                "CurseForge Details! Streamer",     // none: merge order
                "WoWInterface Details! TinyThreat",
                "GitHub Details-Classic",
            ]
        );
    }

    #[test]
    fn a_site_filter_keeps_entries_with_any_hit_from_a_chosen_site() {
        let r = details();
        let mut view = SearchView::default();
        view.toggle(Site::Github);
        // Details! stays: one of its three hits is on GitHub.
        assert_eq!(view.order(&r, |_| true), [0, 3, 4, 5]);
        // Sites add up.
        view.toggle(Site::WowInterface);
        assert_eq!(view.order(&r, |_| true), [0, 2, 3, 4, 5]);
        // Toggled again, a site goes; all sites clears the filter.
        view.toggle(Site::Github);
        assert_eq!(view.order(&r, |_| true), [0, 2]);
        view.all_sites();
        assert!(view.sites().is_empty());
        assert_eq!(view.order(&r, |_| true).len(), r.len());
    }

    #[test]
    fn filters_sort_and_the_confirmed_chip_combine() {
        let mut r = details();
        // Only the WoWInterface file of TinyThreat lists this build.
        r[2].hits[0].compat = Compat::Exact;
        r[0].hits[1].compat = Compat::Older { built_for: 110_207 };
        let mut view = SearchView {
            sort: Sort::Downloads,
            ..SearchView::default()
        };
        view.toggle(Site::WowInterface);
        view.toggle(Site::Github);
        assert_eq!(view.order(&r, Found::confirmed), [0, 2]);
        // GitHub alone: nothing confirmed comes from it but Details!.
        view.toggle(Site::WowInterface);
        assert_eq!(view.order(&r, Found::confirmed), [0]);
        view.toggle(Site::Github);
        view.toggle(Site::Tukui);
        assert!(view.order(&r, Found::confirmed).is_empty());
    }

    #[test]
    fn the_chosen_site_leads_the_row_and_the_page() {
        let r = details();
        let mut view = SearchView::default();
        let providers = |hits: Vec<&Hit>| hits.iter().map(|h| h.source.provider()).collect::<Vec<_>>();
        assert_eq!(
            providers(view.hits(&r[0])),
            ["CurseForge", "WoWInterface", "GitHub"]
        );
        let sources: Vec<SourceRef> = r[0].hits.iter().map(|h| h.source.clone()).collect();
        assert_eq!(view.preferred(&sources), 0);
        view.toggle(Site::Github);
        assert_eq!(
            providers(view.hits(&r[0])),
            ["GitHub", "CurseForge", "WoWInterface"]
        );
        assert_eq!(view.preferred(&sources), 2);
        // None of the page's sources is chosen: the first one.
        assert_eq!(view.preferred(&sources[..2]), 0);
    }

    #[test]
    fn the_bar_offers_only_what_does_something() {
        let r = details();
        assert_eq!(sites_in(&r), [Site::CurseForge, Site::WowInterface, Site::Github]);
        assert!(has_downloads(&r) && has_stars(&r));
        // GitHub-only results: no downloads to sort by.
        let forks = &r[3..];
        assert_eq!(sites_in(forks), [Site::Github]);
        assert!(!has_downloads(forks));
        // Catalog-only results: no stars.
        assert!(!has_stars(&r[1..3]));
        assert!(sites_in(&[]).is_empty());
    }

    #[test]
    fn sites_name_themselves_like_their_sources() {
        for s in [
            SourceRef::CurseForge { id: 1 },
            SourceRef::CurseForgeSlug {
                slug: "details".into(),
            },
            SourceRef::WowInterface { id: 1 },
            SourceRef::Tukui { slug: "elvui".into() },
            SourceRef::Github {
                owner: "o".into(),
                repo: "r".into(),
                tag_prefix: None,
            },
        ] {
            assert_eq!(Site::of(&s).map(Site::label), Some(s.provider()));
        }
    }
}
