//! Núcleo do Regente: modelo de dados, protocolo do socket, caminhos, fluxos fixos e
//! edição segura de arquivos de configuração. Usado pelo daemon, pela CLI e pelo app.

pub mod files;
pub mod flow;
pub mod model;
pub mod paths;
pub mod proto;
pub mod usage;

pub use model::*;
