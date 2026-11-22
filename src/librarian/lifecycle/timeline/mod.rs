//! The box timeline: decisions are lifecycle entries in box folders, and a decision's standing
//! depends on documents in other boxes. `load` is the I/O layer that finds and parses exactly the
//! documents a box's decisions need; the pure judgements over that document set sit beside it.

pub mod load;
