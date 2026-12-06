mod call;
pub use call::*;

mod load_local;
pub use load_local::*;

mod index;
pub use index::*;

mod initialize_array;
pub use initialize_array::*;

mod phi;
pub use phi::*;

mod initialize_struct;
pub use initialize_struct::*;

mod access;
pub use access::*;

mod arithmetic;
pub use arithmetic::*;

mod create_closure;
pub use create_closure::*;

mod guard_phi;
pub use guard_phi::*;

mod is;
pub use is::*;
