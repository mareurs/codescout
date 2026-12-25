//! Knowledge Graph core substrate: core relation ontology, closed-world YAML relation shapes,
//! semi-naive stratified Datalog evaluator, and Rattle-style structured failure witnesses.

pub mod datalog;
pub mod delivery;
pub mod find_rank;
pub mod garden;
pub mod hydrate;
pub mod ontology;
pub mod overlay;
pub mod repo_graph;
pub mod shapes;
pub mod shortlist;
pub mod witness;
