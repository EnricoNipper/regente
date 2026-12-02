//! Fluxos fixos: arquivos YAML em `~/.config/regente/fluxos/` que montam um andar
//! inteiro (roles, terminais, layout, fixações e conexões) de uma vez.
//!
//! ```yaml
//! nome: oficina
//! parametros: [task_dir]
//! andar: Oficina
//! modo: colmeia
//! areas: foco-centro
//! roles:
//!   - nome: Revisor
//!     prompt: Revise o diff...
//! terminais:
//!   - nome: "Executor · {{task}}"
//!     role: Executor
//!     comando: claude --model opus
//!     dir: "{{task_dir}}"
//!     fixar: 1
//!     tamanho: { mosaico: 2x2, colmeia: foco }
//! conexoes:
//!   - ["Executor · {{task}}", "Revisor · {{task}}"]
//! ```
//!
//! `{{task}}` é automático: o nome da pasta acima de `task_dir` (como em
//! `montar-predio.sh`), ou o próprio nome de `task_dir` quando não há pasta acima.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FlowSize {
    pub mosaico: Option<String>,
    pub colmeia: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum SizeSpec {
    One(String),
    Both(FlowSize),
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FlowRole {
    pub nome: String,
    pub prompt: String,
    /// global (padrão) ou workspace
    pub escopo: Option<String>,
    /// Sobrescreve o prompt quando o role já existe.
    pub atualizar: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FlowTerminal {
    pub nome: String,
    pub preset: Option<String>,
    pub role: Option<String>,
    pub comando: Option<String>,
    pub dir: Option<String>,
    pub andar: Option<String>,
    pub fixar: Option<u8>,
    pub tamanho: Option<SizeSpec>,
    pub maestro: bool,
    pub cor: Option<String>,
    /// Texto mandado ao terminal depois que ele sobe.
    pub enviar: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FlowNote {
    pub nome: String,
    pub conteudo: String,
    pub conectar: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Flow {
    pub nome: String,
    pub descricao: String,
    pub parametros: Vec<String>,
    /// Valores padrão dos parâmetros.
    pub padroes: BTreeMap<String, String>,
    pub workspace: Option<String>,
    pub andar: Option<String>,
    /// Cria o andar com worktree git a partir desta pasta.
    pub worktree_de: Option<String>,
    pub modo: Option<String>,
    pub areas: Option<String>,
    pub roles: Vec<FlowRole>,
    pub terminais: Vec<FlowTerminal>,
    pub notas: Vec<FlowNote>,
    pub conexoes: Vec<Vec<String>>,
    /// Pula terminais com o mesmo nome que já existem.
    pub reaproveitar: bool,
}

pub fn parse(text: &str) -> Result<Flow, String> {
    let flow: Flow = serde_yaml_ng::from_str(text).map_err(|e| format!("YAML inválido: {e}"))?;
    validate(&flow)?;
    Ok(flow)
}

pub fn validate(flow: &Flow) -> Result<(), String> {
    if flow.nome.trim().is_empty() {
        return Err("o fluxo precisa de `nome`".into());
    }
    if flow.terminais.is_empty() && flow.roles.is_empty() && flow.notas.is_empty() {
        return Err("o fluxo não cria nada: falta `terminais`, `roles` ou `notas`".into());
    }
    if let Some(m) = &flow.modo {
        if crate::model::Mode::parse(m).is_none() {
            return Err(format!("modo desconhecido: {m} (use canvas, mosaico ou colmeia)"));
        }
    }
    let mut names = Vec::new();
    for t in &flow.terminais {
        if t.nome.trim().is_empty() {
            return Err("todo terminal precisa de `nome`".into());
        }
        if names.contains(&t.nome) {
            return Err(format!("terminal repetido: {}", t.nome));
        }
        names.push(t.nome.clone());
        if let Some(a) = t.fixar {
            if !(1..=4).contains(&a) {
                return Err(format!("{}: `fixar` precisa ser de 1 a 4", t.nome));
            }
        }
        match &t.tamanho {
            Some(SizeSpec::One(s)) => check_size(&t.nome, s)?,
            Some(SizeSpec::Both(b)) => {
                if let Some(s) = &b.mosaico {
                    if !crate::model::SIZES_MOSAICO.contains(&s.as_str()) {
                        return Err(format!("{}: tamanho do mosaico inválido: {s}", t.nome));
                    }
                }
                if let Some(s) = &b.colmeia {
                    if !crate::model::SIZES_COLMEIA.contains(&s.as_str()) {
                        return Err(format!("{}: tamanho da colmeia inválido: {s}", t.nome));
                    }
                }
            }
            None => {}
        }
    }
    for c in &flow.conexoes {
        if c.len() != 2 {
            return Err(format!("conexão precisa de dois nomes: {c:?}"));
        }
    }
    for r in &flow.roles {
        if r.nome.trim().is_empty() || r.prompt.trim().is_empty() {
            return Err("todo role precisa de `nome` e `prompt`".into());
        }
    }
    Ok(())
}

fn check_size(name: &str, s: &str) -> Result<(), String> {
    if crate::model::SIZES_MOSAICO.contains(&s) || crate::model::SIZES_COLMEIA.contains(&s) {
        Ok(())
    } else {
        Err(format!("{name}: tamanho inválido: {s}"))
    }
}

impl SizeSpec {
    /// (mosaico, colmeia) com o equivalente quando só um foi dado.
    pub fn resolve(&self) -> (String, String) {
        use crate::model::*;
        match self {
            SizeSpec::One(s) if SIZES_MOSAICO.contains(&s.as_str()) => (s.clone(), colmeia_for_mosaico(s).into()),
            SizeSpec::One(s) => (mosaico_for_colmeia(s).into(), s.clone()),
            SizeSpec::Both(b) => {
                let m = b.mosaico.clone();
                let c = b.colmeia.clone();
                match (m, c) {
                    (Some(m), Some(c)) => (m, c),
                    (Some(m), None) => (m.clone(), colmeia_for_mosaico(&m).into()),
                    (None, Some(c)) => (mosaico_for_colmeia(&c).into(), c),
                    (None, None) => ("1x1".into(), "normal".into()),
                }
            }
        }
    }
}

/// Valores finais dos parâmetros: padrões + os passados + `task` automático.
pub fn bind(flow: &Flow, given: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let mut vars = flow.padroes.clone();
    for (k, v) in given {
        vars.insert(k.clone(), v.clone());
    }
    let missing: Vec<&String> = flow.parametros.iter().filter(|p| !vars.contains_key(*p)).collect();
    if !missing.is_empty() {
        return Err(format!(
            "faltam parâmetros: {}",
            missing.iter().map(|m| format!("--{m}")).collect::<Vec<_>>().join(" ")
        ));
    }
    if !vars.contains_key("task") {
        if let Some(dir) = vars.get("task_dir") {
            let p = crate::paths::expand(dir);
            let task = p
                .parent()
                .filter(|parent| parent.file_name().is_some() && p.file_name().is_some() && parent.parent().map(|g| g.ends_with("worktrees")).unwrap_or(false))
                .and_then(|parent| parent.file_name())
                .or_else(|| p.file_name())
                .map(|s| s.to_string_lossy().to_string());
            if let Some(t) = task {
                vars.insert("task".into(), t);
            }
        }
    }
    Ok(vars)
}

/// Troca `{{nome}}` pelos valores. Variável desconhecida é erro.
pub fn render(text: &str, vars: &BTreeMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find("}}").ok_or_else(|| format!("`{{{{` sem fechar em: {text}"))?;
        let key = after[..end].trim();
        let value = vars.get(key).ok_or_else(|| format!("parâmetro desconhecido: {{{{{key}}}}}"))?;
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Exemplo gravado na primeira execução, equivalente ao `montar-predio.sh`.
/// Fluxo de exemplo com as skills do Matt Pocock (plugin `mattpocock-skills`):
/// alinhar e fatiar, implementar com TDD e revisar, cada etapa num agente.
pub const EXAMPLE_FEATURE: &str = r#"# Uma feature do começo ao fim com as skills do Matt Pocock
# (claude plugins install mattpocock-skills; rode /setup-matt-pocock-skills uma vez no repo).
# Uso: regente flow run feature --task_dir ~/projetos/app
# Depois diga ao Planejar o que quer construir; ele começa pelo /grill-with-docs.
nome: feature
descricao: Planejar, implementar com TDD e revisar uma feature com as skills do Matt
parametros: [task_dir]
andar: "Feature · {{task}}"
modo: mosaico
areas: dois-focos
reaproveitar: true
roles:
  - nome: Planejador
    prompt: >-
      Você alinha e fatia o trabalho, sem escrever código. Comece com
      /mattpocock-skills:grill-with-docs até a ideia ficar clara (atualize o
      CONTEXT.md e as ADRs), depois /mattpocock-skills:to-spec e
      /mattpocock-skills:to-tickets. Se o trabalho não couber numa sessão, use
      /mattpocock-skills:wayfinder. Quando os tickets existirem, avise o
      terminal Implementar do seu andar
      com `maestri ask "<nome dele>" "tickets prontos: <lista>"`. Rode `maestri list`
      primeiro para ver os nomes.
  - nome: Implementador
    prompt: >-
      Você implementa um ticket por vez com /mattpocock-skills:implement e
      /mattpocock-skills:tdd (teste falhando primeiro). Para bugs difíceis use
      /mattpocock-skills:diagnosing-bugs. Ao fechar cada ticket, peça revisão com
      `maestri ask "<nome do Revisar>" "revise o ticket <n>: <resumo>"` e trate os
      bloqueantes antes do próximo. Rode `maestri list` primeiro para ver os nomes.
  - nome: Revisor
    prompt: >-
      Você revisa sem alterar arquivos. Use /mattpocock-skills:code-review contra o
      ponto em que o ticket começou. Responda com uma lista curta separada em
      bloqueante e sugestão, cada item com arquivo e linha. A cada poucos tickets,
      rode /mattpocock-skills:improve-codebase-architecture e mande os candidatos
      ao Planejador. Rode `maestri list` primeiro.
terminais:
  - nome: "Planejar · {{task}}"
    role: Planejador
    preset: Claude Code
    dir: "{{task_dir}}"
    fixar: 1
  - nome: "Implementar · {{task}}"
    role: Implementador
    preset: Claude Code
    dir: "{{task_dir}}"
    fixar: 2
  - nome: "Revisar · {{task}}"
    role: Revisor
    preset: Claude Code
    dir: "{{task_dir}}"
  - nome: "Shell · {{task}}"
    preset: Shell
    dir: "{{task_dir}}"
conexoes:
  - ["Planejar · {{task}}", "Implementar · {{task}}"]
  - ["Implementar · {{task}}", "Revisar · {{task}}"]
  - ["Revisar · {{task}}", "Planejar · {{task}}"]
"#;

pub const EXAMPLE_OFICINA: &str = r#"# Monta a Oficina de uma tarefa: Executor fixado no foco, Revisor e testes ao lado.
# Uso: regente flow run oficina --task_dir ~/pixforce/platapix/worktrees/<tarefa>/backend
nome: oficina
descricao: Executor + Revisor de uma tarefa num andar próprio
parametros: [task_dir]
andar: Oficina
modo: colmeia
areas: foco-centro
reaproveitar: true
roles:
  - nome: Executor
    prompt: >-
      Implemente um passo do plano por vez. Leia o plano e o código relevante antes
      de editar, rode os testes do passo e avise quem te chamou com
      `maestri ask "<nome>" "passo N pronto: <resumo>"`. Rode `maestri list` primeiro.
  - nome: Revisor
    prompt: >-
      Revise o diff atual (git diff) do worktree da tarefa, sem alterar arquivos.
      Responda com uma lista curta separada em bloqueante e sugestão, cada item com
      arquivo e linha. Rode `maestri list` primeiro.
terminais:
  - nome: "Executor · {{task}}"
    role: Executor
    preset: Claude Code · Opus
    dir: "{{task_dir}}"
    fixar: 1
    tamanho: { mosaico: 2x2, colmeia: foco }
  - nome: "Revisor · {{task}}"
    role: Revisor
    preset: Claude Code · Opus
    dir: "{{task_dir}}"
    tamanho: { mosaico: 2x1, colmeia: normal }
  - nome: "Shell · {{task}}"
    preset: Shell
    dir: "{{task_dir}}"
    tamanho: { mosaico: 1x1, colmeia: compacto }
conexoes:
  - ["Executor · {{task}}", "Revisor · {{task}}"]
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_parses_and_renders() {
        let f = parse(EXAMPLE_OFICINA).unwrap();
        assert_eq!(f.terminais.len(), 3);
        let mut given = BTreeMap::new();
        given.insert("task_dir".to_string(), "/home/x/pixforce/platapix/worktrees/tm-800/backend".to_string());
        let vars = bind(&f, &given).unwrap();
        assert_eq!(vars["task"], "tm-800");
        assert_eq!(render(&f.terminais[0].nome, &vars).unwrap(), "Executor · tm-800");
        assert_eq!(f.terminais[0].tamanho.as_ref().unwrap().resolve(), ("2x2".into(), "foco".into()));
    }

    #[test]
    fn feature_example_is_valid() {
        let f = parse(EXAMPLE_FEATURE).unwrap();
        assert_eq!(f.terminais.len(), 4);
        let mut given = BTreeMap::new();
        given.insert("task_dir".to_string(), "/home/x/projetos/app".to_string());
        let vars = bind(&f, &given).unwrap();
        assert_eq!(vars["task"], "app");
        assert_eq!(render(&f.terminais[0].nome, &vars).unwrap(), "Planejar · app");
        assert_eq!(f.terminais[0].fixar, Some(1));
    }

    #[test]
    fn missing_params_and_bad_values() {
        let f = parse(EXAMPLE_OFICINA).unwrap();
        assert!(bind(&f, &BTreeMap::new()).unwrap_err().contains("--task_dir"));
        assert!(parse("nome: x\nterminais:\n  - nome: a\n    fixar: 5\n").is_err());
        assert!(parse("nome: x\nmodo: grade\nterminais:\n  - nome: a\n").is_err());
        assert!(render("{{nada}}", &BTreeMap::new()).is_err());
    }

    #[test]
    fn task_falls_back_to_dir_name() {
        let f = Flow { nome: "x".into(), parametros: vec!["task_dir".into()], ..Flow::default() };
        let mut given = BTreeMap::new();
        given.insert("task_dir".to_string(), "/tmp/projeto".to_string());
        assert_eq!(bind(&f, &given).unwrap()["task"], "projeto");
    }
}
