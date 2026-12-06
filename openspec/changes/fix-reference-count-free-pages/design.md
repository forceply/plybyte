# Design and qualification boundaries

## Reproducer

100,000 generated records, Reference profile, unfiltered metadata query:
Filter::All, position=None, Sort::Id; limit=20, after=None, exact_total=false.
The application measurements were 961.304 ms uncounted and 940.934 ms
counted, versus 51.354 ms and 1386.558 ms on Compact. They include debug
owner, serialization and process launch; they are not native timings.

The practical candidate is a289b03439ba40f7846e9a75d4dae74e2f1e2f90.

## Diagnosis

Native Pinned::page previously selected the indexed paginator solely on
exact_positions coverage. For this query, page_bits cannot enter its exact
ID-order postings path and calls query_bits, which decodes all matching
headers, allocates rows, sorts and slices. Filter::All produces no candidate
set: neither secondary posting traversal nor intersection is involved.
Compact and Personal call scan_page instead. For ordered ID input the
scanner stops after offset + limit + one matching row for count-free pages,
and continues scanning for exact totals. The native candidate enumeration
uses ordered big-endian header keys or ordered BTreeSet candidates.

## Correction

Choose the existing scanner at the native planner boundary when there is
no exact position predicate and the requested sort is ID. Preserve the
general page_bits contract; both existing non-exact paths encode offset
cursors with the MUTPAGE1 query digest and source generation. No on-disk,
API, or cursor format change. Add page_strategy to explain output. Do not
replace exact postings traversal or non-ID sorting.

## Remaining independent work

The follow-up removes the primary-ID vector prepass from count-free ID
pages via a fallible lazy cursor. Indexed metadata candidate sets are
still materialized; counted and sorted paths retain the original traversal.
Errors encountered during the requested scan propagate; unread rows are
not claimed validated. Prior offset cursors remain valid. Counted all-record metadata queries may benefit from
snapshot table counts after verifying eligibility semantics. Deep offset
pages and non-ID sorted pages need separate evidence for a bounded
rank-window or seek approach. Metadata index candidate sets are still
materialized, with ordered intersections and unions; measure selectivity
before changing their policy. Exact posting pages already stop by game
group and seek candidate blocks for selective metadata; this patch does
not modify those paths.

The standard opening explorer needs a separate qualified projection:
snapshot-scoped header/record-kind visitation without annotations, exact
first mainline occurrence and continuation using validated moves2, either/
both rating and year predicates, stable ranked windows, terminal handling,
per-color rating sums/counts and unscored results. Do not substitute the
unfiltered native aggregate or frequency cache for these semantics.

Coordinate through issue #7; carry the planner patch into the independent
convergence and Material research branches only after review. Do not
automatically repin the qualified application or publish a package.
