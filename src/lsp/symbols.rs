//! The mapping of LSP symbol kinds onto the language-agnostic
//! [`SymbolKind`](crate::symbol_model::SymbolKind).

use crate::symbol_model::SymbolKind;

impl From<lsp_types::SymbolKind> for SymbolKind {
    fn from(k: lsp_types::SymbolKind) -> Self {
        use lsp_types::SymbolKind as L;
        match k {
            L::FILE => Self::File,
            L::MODULE => Self::Module,
            L::NAMESPACE => Self::Namespace,
            L::PACKAGE => Self::Package,
            L::CLASS => Self::Class,
            L::METHOD => Self::Method,
            L::PROPERTY => Self::Property,
            L::FIELD => Self::Field,
            L::CONSTRUCTOR => Self::Constructor,
            L::ENUM => Self::Enum,
            L::INTERFACE => Self::Interface,
            L::FUNCTION => Self::Function,
            L::VARIABLE => Self::Variable,
            L::CONSTANT => Self::Constant,
            L::STRING => Self::String,
            L::NUMBER => Self::Number,
            L::BOOLEAN => Self::Boolean,
            L::ARRAY => Self::Array,
            L::OBJECT => Self::Object,
            L::KEY => Self::Key,
            L::NULL => Self::Null,
            L::ENUM_MEMBER => Self::EnumMember,
            L::STRUCT => Self::Struct,
            L::EVENT => Self::Event,
            L::OPERATOR => Self::Operator,
            L::TYPE_PARAMETER => Self::TypeParameter,
            _ => Self::Unknown,
        }
    }
}
