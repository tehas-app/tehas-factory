//! Each port type to the world's (`to`) and back (`from`).

/// The ports' types as the world writes them.
pub mod to {
    use crate::bindings::tehas::adapter::outcome as w;
    use tehas_ports as p;

    pub fn outcome(_o: &p::Outcome) -> w::Outcome {
        todo!()
    }
    pub fn realm(_r: p::Realm) -> w::Realm {
        todo!()
    }
    pub fn account(_a: &p::Account) -> w::Account {
        todo!()
    }
    pub fn standing(_s: p::Standing) -> w::Standing {
        todo!()
    }
    pub fn report(_r: &p::Report) -> w::Report {
        todo!()
    }
    pub fn actor(_a: &p::Actor) -> w::Actor {
        todo!()
    }
}

/// The world's types read as the ports'.
pub mod from {
    use crate::bindings::tehas::adapter::outcome as w;
    use tehas_ports as p;

    pub fn actor(_a: w::Actor) -> p::Actor {
        todo!()
    }
}
