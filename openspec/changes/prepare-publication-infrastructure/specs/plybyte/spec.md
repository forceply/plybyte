## ADDED Requirements
### Requirement: Explicitly authorized distribution
PlyByte SHALL preserve native runtime identity and require owner authorization
before package or release publication.

#### Scenario: A release candidate is built
- **WHEN** a normal push, pull request or manual rehearsal occurs
- **THEN** the build may produce validation artifacts without registry uploads.

#### Scenario: The owner approves publication
- **WHEN** the reviewed release tag, successful manual rehearsal and protected environment approval agree
- **THEN** the selected registry alone may receive the qualified distribution
- **AND** the API and physical format remain explicitly experimental.
