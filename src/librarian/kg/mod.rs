//! Knowledge Graph core substrate: core relation ontology, closed-world YAML relation shapes,
//! semi-naive stratified Datalog evaluator, and Rattle-style structured failure witnesses.

pub mod datalog;
pub mod hydrate;
pub mod ontology;
pub mod shapes;
pub mod shortlist;
pub mod witness;
