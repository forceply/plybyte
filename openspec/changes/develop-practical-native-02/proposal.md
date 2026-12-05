# Practical native 0.2.x performance and API maturity

## Why
The accepted 0.1.0 internal preview is the immutable baseline. P7 has
actual application needs; P6's measured locality result motivates
bounded Heed batches, not a replacement storage driver.

## What Changes
Add durable progress, transaction-bound views and bounded order-preserving
retrieval. Improve indexing and personal configurations only under
paired semantic/performance gates. Keep the experimental shared API
separate until coordinated adoption is approved.
