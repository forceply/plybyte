# Prepare explicitly approved PlyByte publication

## Why
The accepted internal baseline must eventually be installable outside a
Git checkout. Registry packaging must retain the qualified official native
runtime and not silently consume different upstream native sources.

## What Changes
Stage seven Cargo packages with distinct support names, validate external
archive consumption and build six-platform CLI, Python and JavaScript
artifacts. Use protected manually dispatched publication jobs with trusted
publishing where supported. No automatic uploads, release or format freeze.
