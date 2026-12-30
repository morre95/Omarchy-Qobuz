//! Read-only daily selections from playlist membership. This is independent of
//! the playback queue. A service ID is never a path or a playable catalogue ID.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read};

const MAX_MIXES: usize = 6;
const LENGTH: usize = 25;
const MAX_ENTRIES: usize = 100_000;
const INPUT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Deserialize)]
struct Snapshot {
    day: String,
    playlists: BTreeMap<u64, Vec<u64>>,
    #[serde(default)]
    history: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    id: u64,
    age: u16,
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Recent,
    Play,
    Complete,
    Skip,
}

// Each return adds a bonus. Weight it by the older play so a second
// listen after a long break is not as strong as two recent listens.
fn preferences(events: Vec<Event>) -> HashMap<u64, i32> {
    let mut tallies = HashMap::<u64, (i32, i32)>::new();
    for event in events {
        let weight = match event.age {
            0..=6 => 4,
            7..=29 => 2,
            30..=89 => 1,
            _ => continue,
        };
        let (score, strongest) = tallies.entry(event.id).or_default();
        let points = match event.kind {
            // A recent-list snapshot contains no elapsed listening time.
            Kind::Recent => 1,
            Kind::Skip => -4,
            Kind::Play => 2,
            Kind::Complete => 3,
        };
        *score += points * weight;
        if points > 1 {
            *score += weight.min(*strongest);
            *strongest = weight.max(*strongest);
        }
    }
    tallies
        .into_iter()
        .map(|(id, (score, _))| (id, score.clamp(-48, 48)))
        .collect()
}

#[derive(Serialize, Debug, PartialEq)]
struct Mix {
    seed: u64,
    tracks: Vec<Pick>,
}

#[derive(Serialize, Debug, PartialEq)]
struct Pick {
    id: u64,
    source: u64,
    appearances: usize,
}

// Break ties by ID as well, so row order and hash table iteration never
// determine the result. Stability is scoped to the same player build.
fn order(day: &str, seed: u64, id: u64) -> (u64, u64) {
    let mut hash = DefaultHasher::new();
    (day, seed, id).hash(&mut hash);
    (hash.finish(), id)
}

type List = BTreeSet<u64>;

// A shared song alone is weak evidence. Scale by both list sizes so that
// one huge catch-all list doesn't link every other list to itself.
fn affinity(a: &List, b: &List) -> u64 {
    let shared = a.intersection(b).count() as u64;
    if shared < 2 {
        return 0;
    }
    1_000_000 * shared * shared / (a.len() * b.len()) as u64
}

fn build(snapshot: Snapshot) -> Result<Vec<Mix>, &'static str> {
    let Snapshot {
        day,
        playlists,
        history,
    } = snapshot;
    if day.is_empty()
        || day.len() > 32
        || playlists.len() > 5000
        || history.len() > 20_000
        || playlists.values().map(Vec::len).sum::<usize>() > MAX_ENTRIES
    {
        return Err("invalid or oversized mix input");
    }
    let scores = preferences(history);
    let score = |id: &u64| scores.get(id).copied().unwrap_or_default();
    let mut lists = BTreeMap::new();
    let mut frequency = HashMap::new();
    for (id, entries) in playlists {
        if id == 0 || entries.contains(&0) {
            return Err("playlist and track IDs must be positive");
        }
        let tracks: List = entries.into_iter().collect();
        for &track in &tracks {
            *frequency.entry(track).or_insert(0) += 1;
        }
        if !tracks.is_empty() {
            lists.insert(id, tracks);
        }
    }

    let mut candidates: Vec<_> = lists.keys().copied().collect();
    candidates.sort_by_key(|&id| order(&day, 0, id));
    let mut used = HashSet::new();
    let mut result = Vec::new();
    while !candidates.is_empty() && result.len() < MAX_MIXES {
        // Prefer a full mix, even if a small list ranked first today.
        let size = |id: &u64| {
            lists[id]
                .iter()
                .filter(|t| !used.contains(*t))
                .take(LENGTH)
                .count()
        };
        // Personalise four seeds. Leave the final two open to discovery.
        // Divide by the square root of the size to limit large catch-all lists.
        let support = |id: &u64| {
            let list = &lists[id];
            let shared = list.iter().filter(|t| frequency[*t] > 1).take(4).count();
            let interest = if scores.is_empty() {
                0
            } else {
                list.iter()
                    .filter(|t| !used.contains(*t))
                    .map(score)
                    .sum::<i32>()
                    * 100
                    / list.len().isqrt() as i32
            };
            (interest, shared)
        };
        let seed = *candidates
            .iter()
            .rev()
            .max_by_key(|id| {
                (
                    size(id),
                    if result.len() < 4 {
                        support(id)
                    } else {
                        (0, 0)
                    },
                )
            })
            .unwrap();
        let base = &lists[&seed];
        if size(&seed) == 0 {
            break;
        }
        let mut neighbors = Vec::new();
        let mut similar = HashSet::new();
        for (&other, list) in &lists {
            if other == seed {
                continue;
            }
            let score = affinity(base, list);
            if score >= 1_600 {
                neighbors.push((score, other));
            }
            if score >= 360_000 {
                similar.insert(other);
            }
        }
        candidates.retain(|&id| id != seed && !similar.contains(&id));
        neighbors.sort_by_key(|&(score, id)| (std::cmp::Reverse(score), id));

        let mut repeated = vec![];
        let mut singles = vec![];
        let mut related = vec![];
        let mut favorites = vec![];
        let mut deferred = vec![];
        for &id in base {
            if used.contains(&id) {
                continue;
            }
            let pool = if score(&id) > 0 {
                &mut favorites
            } else if score(&id) < 0 {
                &mut deferred
            } else if frequency[&id] > 1 {
                &mut repeated
            } else {
                &mut singles
            };
            pool.push((id, seed));
        }
        let mut seen = HashSet::new();
        for (_, source) in neighbors.into_iter().take(2) {
            for &id in &lists[&source] {
                if !base.contains(&id) && !used.contains(&id) && seen.insert(id) && score(&id) >= 0
                {
                    related.push((id, source));
                }
            }
        }
        for pool in [
            &mut repeated,
            &mut singles,
            &mut related,
            &mut favorites,
            &mut deferred,
        ] {
            pool.sort_by_cached_key(|&(id, _)| (score(&id), order(&day, seed, id)));
        }

        let mut tracks = Vec::new();
        for i in 0..LENGTH {
            // Reserve every fourth slot for a related list. If the seed
            // runs out, keep the mix short rather than filling it with extras.
            let choice = match i % 4 {
                0 => favorites.pop().or_else(|| repeated.pop()),
                3 => related.pop(),
                _ => singles.pop(),
            };
            let Some((id, source)) = choice
                .or_else(|| singles.pop())
                .or_else(|| repeated.pop())
                .or_else(|| favorites.pop())
                .or_else(|| deferred.pop())
            else {
                break;
            };
            used.insert(id);
            tracks.push(Pick {
                id,
                source,
                appearances: frequency[&id],
            });
        }
        result.push(Mix { seed, tracks });
    }
    Ok(result)
}

pub fn preview() -> omarchy_qobuz_player::Result<()> {
    let mut data = Vec::new();
    io::stdin()
        .lock()
        .take(INPUT_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > INPUT_BYTES {
        return Err("mix input too large".into());
    }
    let mixes = build(serde_json::from_slice(&data)?)?;
    serde_json::to_writer(io::stdout().lock(), &mixes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixes(day: &str, lists: &[Vec<u64>]) -> Vec<Mix> {
        build(Snapshot {
            day: day.into(),
            history: vec![],
            playlists: lists
                .iter()
                .enumerate()
                .map(|(i, tracks)| (i as u64 + 1, tracks.clone()))
                .collect(),
        })
        .unwrap()
    }

    #[test]
    fn stable_within_a_day_despite_row_order_and_rotates() {
        let mut lists = vec![(1..=100).collect(), (80..=180).collect()];
        let today = mixes("2026-12-30", &lists);
        lists[0].reverse();
        lists[1].push(150);
        assert_eq!(today, mixes("2026-12-30", &lists));
        assert_ne!(today, mixes("2026-12-31", &lists));
    }

    #[test]
    fn groups_by_overlap_and_preserves_provenance() {
        let lists = [
            (1..=80).collect(),
            (60..=140).collect(),
            (141..=200).collect(),
        ];
        let result = mixes("day", &lists);
        assert_eq!(result.len(), 3);
        let first = &result[0];
        assert_ne!(first.seed, 3);
        assert_eq!(
            first
                .tracks
                .iter()
                .filter(|t| t.source != first.seed)
                .count(),
            6
        );
        assert!(first.tracks.iter().all(|t| t.source != 3));
        assert!(
            result
                .iter()
                .find(|m| m.seed == 3)
                .unwrap()
                .tracks
                .iter()
                .all(|t| t.source == 3)
        );
        let mut ids = HashSet::new();
        for mix in result {
            for track in mix.tracks {
                assert!(ids.insert(track.id));
                assert!(lists[track.source as usize - 1].contains(&track.id));
                assert_eq!(
                    track.appearances,
                    lists.iter().filter(|l| l.contains(&track.id)).count()
                );
            }
        }
    }

    #[test]
    fn empty_small_duplicate_and_unrelated_lists() {
        assert!(mixes("day", &[vec![]]).is_empty());
        let small = mixes("day", &[vec![8, 8, 8]]);
        assert_eq!(
            small[0].tracks,
            vec![Pick {
                id: 8,
                source: 1,
                appearances: 1
            }]
        );
        let twins = mixes("day", &[(1..50).collect(), (1..50).collect()]);
        assert_eq!(twins.len(), 1);
        assert_eq!(twins[0].tracks.len(), LENGTH);
        let independent = mixes("day", &(1..=10).map(|id| vec![id]).collect::<Vec<_>>());
        assert_eq!(independent.len(), MAX_MIXES);
        assert!(independent.iter().all(|mix| mix.tracks.len() == 1));
    }

    #[test]
    fn learns_from_replays_and_skips_without_losing_discovery() {
        let history = vec![
            Event {
                id: 1,
                age: 0,
                kind: Kind::Play,
            },
            Event {
                id: 2,
                age: 1,
                kind: Kind::Complete,
            },
            Event {
                id: 3,
                age: 1,
                kind: Kind::Play,
            },
            Event {
                id: 3,
                age: 0,
                kind: Kind::Play,
            },
            Event {
                id: 4,
                age: 0,
                kind: Kind::Skip,
            },
        ];
        let result = build(Snapshot {
            day: "today".into(),
            history,
            playlists: BTreeMap::from([(1, (1..=26).collect())]),
        })
        .unwrap();
        let picks = &result[0].tracks;
        assert_eq!((picks[0].id, picks[4].id, picks[8].id), (3, 2, 1));
        assert_eq!(picks.len(), 25);
        assert!(!picks.iter().any(|t| t.id == 4));
    }

    #[test]
    fn a_recent_track_has_half_the_weight_of_a_measured_play() {
        let scores = preferences(vec![
            Event {
                id: 1,
                age: 0,
                kind: Kind::Recent,
            },
            Event {
                id: 2,
                age: 0,
                kind: Kind::Play,
            },
        ]);
        assert_eq!(scores[&1], 4);
        assert_eq!(scores[&2], 8);
    }

    #[test]
    fn older_events_fade_and_repeated_skips_can_outweigh_a_play() {
        let scores = preferences(vec![
            Event {
                id: 1,
                age: 0,
                kind: Kind::Play,
            },
            Event {
                id: 2,
                age: 10,
                kind: Kind::Play,
            },
            Event {
                id: 3,
                age: 89,
                kind: Kind::Play,
            },
            Event {
                id: 4,
                age: 90,
                kind: Kind::Complete,
            },
            Event {
                id: 5,
                age: 0,
                kind: Kind::Complete,
            },
            Event {
                id: 5,
                age: 0,
                kind: Kind::Skip,
            },
            Event {
                id: 5,
                age: 1,
                kind: Kind::Skip,
            },
        ]);
        assert!(scores[&1] > scores[&2] && scores[&2] > scores[&3]);
        assert!(!scores.contains_key(&4));
        assert!(scores[&5] < 0);
    }

    #[test]
    fn a_favorite_can_bring_its_own_list_into_the_mix() {
        let playlists = (1..=12)
            .map(|id| (id, (id * 100..id * 100 + 80).collect()))
            .collect();
        let snapshot = Snapshot {
            day: "today".into(),
            playlists,
            history: vec![Event {
                id: 800,
                age: 0,
                kind: Kind::Play,
            }],
        };
        let result = build(snapshot).unwrap();
        assert_eq!(result[0].seed, 8);
        assert_eq!(result[0].tracks[0].id, 800);
        assert_eq!(result.len(), MAX_MIXES);
    }

    #[test]
    fn rejects_bad_ids_and_oversized_input() {
        for tracks in [vec![0], vec![1; MAX_ENTRIES + 1]] {
            let playlists = BTreeMap::from([(1, tracks)]);
            assert!(
                build(Snapshot {
                    day: "day".into(),
                    history: vec![],
                    playlists
                })
                .is_err()
            );
        }
    }
}
