# Accelerate certified unfiltered combined-scope native pages

Applications list both games and analysis by default. The 0.3.0 native counted ID-page fast path only admits `Games`, so a database containing exclusively games can perform a full metadata scan for the semantically equivalent `GamesAndAnalysis` page. Reuse the existing generation-bound all-game domain proof and native count/cursor path for the unfiltered counted union scope. Preserve mixed/uncertified fallback, non-ID sorts, filters, cancellation, cursor identity, storage and durability. No dependency or file-format change.
