//! The operator's tests, one program: a module per law file, so a change
//! in a crate they read links one program instead of one per file. The walk
//! laws stand apart, in tests/walk_laws.rs: they switch the whole process.

mod clone_git;
mod door_keeper;
mod links;
mod padded;
mod user_units;

mod ask_laws;
mod budget_laws;
mod cases;
mod drive;
mod engine_laws;
mod engine_memory_laws;
mod fs_laws;
mod gate;
mod gate_real_laws;
mod git_laws;
mod js_proof_laws;
mod limits;
mod log_laws;
mod model_laws;
mod module_laws;
mod nofollow_laws;
mod program;
mod rundir_laws;
mod rundirs_laws;
mod service_laws;
mod settle_laws;
mod supervise_laws;
mod tool_laws;
mod vet_laws;
mod wasi_laws;
