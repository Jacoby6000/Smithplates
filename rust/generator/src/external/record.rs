//! Map explicitly selected Askama view fields to the checked interpreter.
//! The type comes from the Rust field, even for empty lists and absent options.
pub(crate) use super::schema::{Data, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(PartialEq, Eq)]
pub(crate) struct Definition {
    pub name: &'static str,
    pub fields: &'static [(&'static str, Type)],
    pub methods: &'static [(&'static str, &'static [Type], Type)],
}

impl std::fmt::Debug for Definition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

pub(crate) trait Access {
    fn field(&self, key: &str) -> Data<'_>;
    fn call(&self, key: &str, args: &[Data<'_>]) -> Data<'_>;
}

pub(crate) trait Expose {
    const TYPE: Type;
    fn data(&self) -> Data<'_>;
}

pub(crate) const fn field_type<T, F: Expose>(_: fn(&T) -> &F) -> Type {
    F::TYPE
}

impl<T: Expose + ?Sized> Expose for &T {
    const TYPE: Type = T::TYPE;
    fn data(&self) -> Data<'_> {
        (**self).data()
    }
}

impl Expose for str {
    const TYPE: Type = Type::Text;
    fn data(&self) -> Data<'_> {
        Data::text(self)
    }
}

impl Expose for String {
    const TYPE: Type = Type::Text;
    fn data(&self) -> Data<'_> {
        self.as_str().data()
    }
}

impl Expose for bool {
    const TYPE: Type = Type::Bool;
    fn data(&self) -> Data<'_> {
        Data::Bool(*self)
    }
}

impl Expose for u64 {
    const TYPE: Type = Type::Int;
    fn data(&self) -> Data<'_> {
        Data::Int(*self)
    }
}

impl<T: Expose> Expose for Option<T> {
    const TYPE: Type = Type::Optional(&T::TYPE);
    fn data(&self) -> Data<'_> {
        Data::optional(self.as_ref().map(Expose::data))
    }
}

macro_rules! sequence {
    ($($ty:ty),*) => {$(
        impl<T: Expose> Expose for $ty {
            const TYPE: Type = Type::List(&T::TYPE);
            fn data(&self) -> Data<'_> { Data::list(self.iter().map(Expose::data)) }
        }
    )*};
}
sequence!(Vec<T>, [T], BTreeSet<T>);

impl<K: Expose, V: Expose> Expose for (K, V) {
    const TYPE: Type = Type::Pair(&K::TYPE, &V::TYPE);
    fn data(&self) -> Data<'_> {
        Data::Pair(Rc::new((self.0.data(), self.1.data())))
    }
}

impl<K: Expose, V: Expose> Expose for BTreeMap<K, V> {
    const TYPE: Type = Type::List(&<(K, V)>::TYPE);
    fn data(&self) -> Data<'_> {
        Data::list(
            self.iter()
                .map(|(k, v)| Data::Pair(Rc::new((k.data(), v.data())))),
        )
    }
}

// List fields and callable methods together. Only these names are visible
// in source files. No runtime lookup of arbitrary Rust functions is possible.
macro_rules! expose {
    ($ty:ty { $($field:ident),* $(,)? }
        $(methods { $($method:ident),* $(,)? })?
        $(computed { $($computed:ident : $kind:ident),* $(,)? })?
    ) => {
        const _: () = {
            use $crate::external::record::{Access, Data, Definition, Expose, Type as ViewType};
            impl Expose for $ty {
                const TYPE: ViewType = ViewType::Record(&Definition {
                    name: stringify!($ty),
                    fields: &[$((stringify!($field), $crate::external::record::field_type(|value: &Self| &value.$field))),*],
                    methods: &[
                        $($((stringify!($method), &[ViewType::Text], ViewType::Text),)*)?
                        $($((stringify!($computed), &[], $crate::expose!(@type $kind)),)*)?
                    ],
                });
                fn data(&self) -> Data<'_> { Data::Record(self) }
            }
            impl Access for $ty {
                fn field(&self, key: &str) -> Data<'_> {
                    match key {
                        $(stringify!($field) => self.$field.data(),)*
                        _ => unreachable!("checked field"),
                    }
                }
                fn call(&self, key: &str, _args: &[Data<'_>]) -> Data<'_> {
                    match key {
                        $($(stringify!($method) => Data::text(self.$method(_args[0].as_str())),)*)?
                        $($(stringify!($computed) => $crate::expose!(@value $kind self.$computed()),)*)?
                        _ => unreachable!("checked method"),
                    }
                }
            }
        };
    };
    (@type TextList) => { ViewType::List(&ViewType::Text) };
    (@type $kind:ident) => { ViewType::$kind };
    (@value Text $value:expr) => { Data::text($value) };
    (@value Bool $value:expr) => { Data::Bool($value) };
    (@value TextList $value:expr) => { Data::list($value.into_iter().map(Data::text)) };
}
pub(crate) use expose;
