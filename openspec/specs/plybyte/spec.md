# plybyte Specification

## Purpose
TBD - created by archiving change prepare-native-developer-preview. Update Purpose after archive.

## Requirements

### Requirement: Independent native developer preview
PlyByte SHALL develop the selected native storage and query implementation
independently of experimental common API adoption.

#### Scenario: Application opens a native collection
- **WHEN** a developer creates or opens a developer-preview collection
- **THEN** reads, searches and writes use the same qualified native implementation
- **AND** experimental comparison engines are not required dependencies.

#### Scenario: Coordinated convergence is incomplete
- **WHEN** the native developer preview meets its own acceptance gates
- **THEN** the common API experiment is not a prerequisite for review
- **AND** public adoption and physical format freeze require explicit owner approval.
