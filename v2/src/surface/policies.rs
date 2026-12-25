//! Policies in Rails: the rails of a policy ([Y13]) and its plain form
//! ([G9]), what its lines say ([U30]), where it is in force ([U31]) and the
//! warnings about one ([U32]). A policy is elaborated into the policy of the
//! core once every instance of the program is known: a line for a generic
//! control is one for each of its instances ([W19]).

use super::{
    DeclarationHead, Elaborator, Error, FormatLines, NameLayout, Parser, ResolvedContract,
    SignatureLines, Tok, TopDecl, Warning, fail, generics, lex_fragment, rail_block, strip_comment,
};
use crate::syntax::{
    Declaration, PolicyDecl, PolicyEvent, PolicyLine, PolicyRule, PolicyState, PolicyStep,
    PolicySubject, Program, RequireDecl,
};
use crate::typed::BuiltinOp;

#[derive(Clone, Debug)]
pub(super) struct SurfacePolicy {
    pub(super) name: String,
    pub(super) public: bool,
    head: DeclarationHead,
    /// The name of the subject and its resource type.
    subject: Option<(String, String)>,
    states: Vec<SurfaceState>,
    pub(super) line: u32,
}

#[derive(Clone, Debug)]
struct SurfaceState {
    name: String,
    /// Whether an empty line of the rail stands before it.
    blank_before: bool,
    lines: Vec<SurfaceLine>,
    line: u32,
}

#[derive(Clone, Debug)]
struct SurfaceLine {
    rule: SurfaceRule,
    line: u32,
}

#[derive(Clone, Debug)]
enum SurfaceRule {
    Forbidden(SurfaceEvent),
    Steps {
        event: SurfaceEvent,
        steps: Vec<SurfaceStep>,
        /// Whether each step has a line of its own.
        vertical: bool,
    },
    Effect(String),
    Exit(Option<String>),
}

#[derive(Clone, Debug)]
struct SurfaceEvent {
    /// The operation as its file names it.
    written: String,
    /// The operation by its name in the core, and the subject.
    event: PolicyEvent,
}

#[derive(Clone, Debug)]
struct SurfaceStep {
    /// `…g`, for the alternatives of `g` that have no step of their own.
    is_group: bool,
    alternative: String,
    target: Target,
    line: u32,
}

#[derive(Clone, Debug)]
enum Target {
    /// A step without an arrow.
    Stays,
    State(String),
    Forbidden,
}

/// `require f satisfies p̄`.
#[derive(Clone, Debug)]
pub(super) struct SurfaceRequire {
    /// The control as its file names it, and its name in the core.
    written: String,
    pub(super) control: String,
    pub(super) policies: Vec<String>,
    head: DeclarationHead,
    satisfies: Option<u32>,
    layouts: Vec<NameLayout>,
    pub(super) line: u32,
}

/// The names after `keeps` or `satisfies`.
pub(super) fn policy_names(parser: &mut Parser) -> Result<(Vec<String>, Vec<NameLayout>), Error> {
    let (mut names, mut layouts) = (Vec::new(), Vec::new());
    loop {
        let start = parser.pos;
        let name = parser.qname("U31", "the name of a policy")?;
        layouts.push(parser.name_layout(start, &name));
        names.push(name);
        if !parser.eat(&Tok::Comma) {
            return Ok((names, layouts));
        }
    }
}

/// A requirement after the word `require`.
pub(super) fn read_require(parser: &mut Parser, line: u32) -> Result<SurfaceRequire, Error> {
    let control = parser.qname("U31", "the name of a control")?;
    let head = parser.declaration_head();
    let satisfies = parser.line_break();
    if !matches!(parser.peek(), Tok::Name(word) if word == "satisfies") {
        return fail(
            parser.line(),
            "U31",
            "expected `satisfies` and the names of policies",
        );
    }
    parser.advance();
    let (policies, layouts) = policy_names(parser)?;
    if parser.peek() != &Tok::End {
        return fail(parser.line(), "U31", "unexpected tokens after `require`");
    }
    Ok(SurfaceRequire {
        written: control.clone(),
        control,
        policies,
        head,
        satisfies,
        layouts,
        line,
    })
}

/// A policy after the word `policy`: its states on the rail that follows in
/// `lines`, or in braces.
pub(super) fn read_policy(
    parser: &mut Parser,
    public: bool,
    lines: &[(u32, &str)],
    index: &mut usize,
    line: u32,
) -> Result<SurfacePolicy, Error> {
    let name = parser.name("U30", "the name of a policy")?;
    let head = parser.declaration_head();
    let subject = if parser.eat(&Tok::LeftParen) {
        let subject = parser.name("U30", "the subject of the policy")?;
        parser.expect(
            Tok::Colon,
            "U30",
            "`:` and the resource type of the subject",
        )?;
        let resource = parser.name("U30", "a resource type")?;
        parser.expect(Tok::RightParen, "U30", "`)` after the subject")?;
        Some((subject, resource))
    } else {
        None
    };
    let states = if parser.eat(&Tok::LeftBrace) {
        plain_states(parser)?
    } else {
        if parser.peek() != &Tok::End {
            return fail(
                parser.line(),
                "Y13",
                "unexpected tokens after the name of a policy",
            );
        }
        railed_states(&rail_block(lines, index, &name, line, "Y13")?)?
    };
    if parser.peek() != &Tok::End {
        return fail(parser.line(), "G9", "unexpected tokens after a policy");
    }
    if states.is_empty() {
        return fail(line, "U30", format!("the policy `{name}` has no state"));
    }
    Ok(SurfacePolicy {
        name,
        public,
        head,
        subject,
        states,
        line,
    })
}

/// The states in braces ([G9]).
fn plain_states(parser: &mut Parser) -> Result<Vec<SurfaceState>, Error> {
    let mut states = Vec::new();
    while !parser.eat(&Tok::RightBrace) {
        let line = parser.line();
        let name = parser.name("U30", "a state of the policy")?;
        parser.expect(Tok::LeftBrace, "G9", "`{` to open the lines of the state")?;
        let mut lines = Vec::new();
        while !parser.eat(&Tok::RightBrace) {
            let read = parser.policy_line()?;
            if matches!(&read.rule, SurfaceRule::Steps { steps, .. } if steps.is_empty()) {
                return fail(
                    parser.line(),
                    "U30",
                    "expected `→ ⊥`, or `:` and where each alternative leads",
                );
            }
            lines.push(read);
            parser.eat(&Tok::Semi);
        }
        states.push(SurfaceState {
            name,
            blank_before: false,
            lines,
            line,
        });
    }
    Ok(states)
}

/// The states on the rail of the policy ([Y13]), each line without it.
fn railed_states(lines: &[(u32, &str)]) -> Result<Vec<SurfaceState>, Error> {
    let mut states: Vec<SurfaceState> = Vec::new();
    let mut blank = false;
    // Whether the last line of the state, and the last step of a line whose
    // steps stand below it, have been read.
    let (mut lines_end, mut steps_end) = (true, true);
    for &(line, raw) in lines {
        let code = strip_comment(raw);
        if code.trim().is_empty() {
            blank |= raw.trim().is_empty();
            continue;
        }
        let step = [("│ ├ ", false, false), ("│ └ ", false, true)]
            .into_iter()
            .chain([("  ├ ", true, false), ("  └ ", true, true)])
            .find_map(|(rail, of_last, last)| Some((code.strip_prefix(rail)?, of_last, last)));
        if let Some((text, of_last, last)) = step {
            let above = states.last_mut().and_then(|state| state.lines.last_mut());
            let Some(SurfaceLine {
                rule:
                    SurfaceRule::Steps {
                        steps,
                        vertical: true,
                        ..
                    },
                ..
            }) = above
            else {
                return fail(line, "Y13", "a step stands below the operation it is of");
            };
            if steps_end {
                return fail(line, "Y13", "no step of the operation may follow `└`");
            }
            if of_last != lines_end {
                return fail(
                    line,
                    "Y13",
                    "a step carries the rail `│ ` of the lines above it, and two spaces under the last of them",
                );
            }
            let mut parser = Parser::new(lex_fragment(text, line)?);
            steps.push(parser.policy_step()?);
            steps_end = last;
            nothing_follows(&parser)?;
            continue;
        }
        if !steps_end {
            return fail(line, "Y13", "the steps of the operation above end with `└`");
        }
        let rule = [("├ ", false), ("└ ", true)]
            .into_iter()
            .find_map(|(rail, last)| Some((code.strip_prefix(rail)?, last)));
        if let Some((text, last)) = rule {
            let Some(state) = states.last_mut() else {
                return fail(line, "Y13", "the first line of a policy names a state");
            };
            if lines_end && !state.lines.is_empty() {
                return fail(line, "Y13", "no line of the state may follow `└`");
            }
            let mut parser = Parser::new(lex_fragment(text, line)?);
            let read = parser.policy_line()?;
            steps_end = !matches!(&read.rule, SurfaceRule::Steps { steps, .. } if steps.is_empty());
            nothing_follows(&parser)?;
            state.lines.push(read);
            lines_end = last;
            continue;
        }
        if !lines_end {
            return fail(line, "Y13", "the lines of the state above end with `└`");
        }
        if code.starts_with([' ', '│', '├', '└']) {
            return fail(
                line,
                "Y13",
                "a state stands alone on the rail of its policy, and its lines begin with `├ ` and `└ `",
            );
        }
        let mut parser = Parser::new(lex_fragment(code, line)?);
        let name = parser.name("U30", "a state of the policy")?;
        nothing_follows(&parser)?;
        states.push(SurfaceState {
            name,
            blank_before: blank && !states.is_empty(),
            lines: Vec::new(),
            line,
        });
        blank = false;
        lines_end = true;
    }
    let (Some(last), false) = (lines.last(), lines_end && steps_end) else {
        return Ok(states);
    };
    fail(last.0, "Y13", "the last line on a rail begins with `└ `")
}

fn nothing_follows(parser: &Parser) -> Result<(), Error> {
    if parser.peek() == &Tok::End {
        return Ok(());
    }
    fail(
        parser.line(),
        "Y13",
        format!(
            "unexpected {} in a policy",
            super::describe_tok(parser.peek())
        ),
    )
}

impl Parser {
    /// A line of a state. One whose steps stand below it has none here.
    fn policy_line(&mut self) -> Result<SurfaceLine, Error> {
        let line = self.line();
        let rule = self.policy_rule()?;
        Ok(SurfaceLine { rule, line })
    }

    fn policy_rule(&mut self) -> Result<SurfaceRule, Error> {
        if self.eat(&Tok::Uses) {
            let effect = self.qname("U30", "an effect")?;
            self.forbidden()?;
            return Ok(SurfaceRule::Effect(effect));
        }
        if self.eat(&Tok::Exit) {
            let alternative = match self.peek() {
                Tok::Arrow => None,
                _ => Some(self.name("U30", "an alternative")?),
            };
            self.forbidden()?;
            return Ok(SurfaceRule::Exit(alternative));
        }
        let operation = self.qname("U30", "the name of an operation")?;
        let subject = if self.eat(&Tok::LeftParen) {
            let first = self.name("U30", "the subject of the policy")?;
            let (parameter, name) = if self.eat(&Tok::Colon) {
                (Some(first), self.name("U30", "the subject of the policy")?)
            } else {
                (None, first)
            };
            self.expect(Tok::RightParen, "U30", "`)` after the subject")?;
            Some(PolicySubject { parameter, name })
        } else {
            None
        };
        let event = SurfaceEvent {
            written: operation.clone(),
            event: PolicyEvent { operation, subject },
        };
        let mut steps = Vec::new();
        if self.eat(&Tok::Colon) {
            loop {
                steps.push(self.policy_step()?);
                if !self.eat(&Tok::Bar) {
                    break;
                }
            }
        } else if self.peek() == &Tok::Arrow {
            self.forbidden()?;
            return Ok(SurfaceRule::Forbidden(event));
        }
        Ok(SurfaceRule::Steps {
            vertical: steps.is_empty(),
            event,
            steps,
        })
    }

    fn policy_step(&mut self) -> Result<SurfaceStep, Error> {
        let line = self.line();
        let is_group = self.eat(&Tok::Ellipsis);
        let alternative = if is_group {
            self.qname("U30", "an outcome group name")?
        } else if self.eat(&Tok::Fault) {
            "fault".to_string()
        } else {
            self.name("U30", "an alternative")?
        };
        let target = if !self.eat(&Tok::Arrow) {
            Target::Stays
        } else if self.eat(&Tok::Impossible) {
            Target::Forbidden
        } else {
            Target::State(self.name("U30", "a state of the policy or `⊥`")?)
        };
        Ok(SurfaceStep {
            is_group,
            alternative,
            target,
            line,
        })
    }

    fn forbidden(&mut self) -> Result<(), Error> {
        self.expect(Tok::Arrow, "U30", "`→ ⊥`")?;
        self.expect(Tok::Impossible, "U30", "`⊥` after `→`")
    }
}

impl SurfacePolicy {
    /// Gives `visit` the name of each operation that the policy speaks of,
    /// and that of each outcome group (`true`), with its line.
    pub(super) fn each_name(
        &mut self,
        visit: &mut dyn FnMut(&mut String, bool, u32) -> Result<(), Error>,
    ) -> Result<(), Error> {
        for line in self.states.iter_mut().flat_map(|state| &mut state.lines) {
            match &mut line.rule {
                SurfaceRule::Forbidden(event) => {
                    visit(&mut event.event.operation, false, line.line)?;
                }
                SurfaceRule::Steps { event, steps, .. } => {
                    visit(&mut event.event.operation, false, line.line)?;
                    for step in steps.iter_mut().filter(|step| step.is_group) {
                        visit(&mut step.alternative, true, step.line)?;
                    }
                }
                SurfaceRule::Effect(_) | SurfaceRule::Exit(_) => {}
            }
        }
        Ok(())
    }
}

/// What a file of the program says of policies, by its place in the program.
type Declared = Vec<(usize, TopDecl)>;

/// The declarations that [`Elaborator::elaborate_policies`] reads.
pub(super) fn declared(decls: &[TopDecl]) -> Declared {
    decls
        .iter()
        .enumerate()
        .filter(|(_, decl)| match decl {
            TopDecl::Policy(_) | TopDecl::Require(_) => true,
            TopDecl::Resource(resource, _) => !resource.keeps.is_empty(),
            _ => false,
        })
        .map(|(index, decl)| (index, decl.clone()))
        .collect()
}

impl Elaborator {
    /// Adds the policies of the program, what is required of its controls
    /// and what its resources keep to the elaborated `program`, which has
    /// every instance of its generic controls.
    pub(super) fn elaborate_policies(
        &mut self,
        declared: Declared,
        program: &mut Program,
        instances: &generics::Instances,
        within: &dyn Fn(usize, Error) -> Error,
    ) -> Result<(), Error> {
        let mut in_force: Vec<String> = Vec::new();
        let mut policies = Vec::new();
        for (index, decl) in declared {
            match decl {
                TopDecl::Policy(policy) => {
                    let core = self
                        .elaborate_policy(&policy, program, instances)
                        .map_err(|error| within(index, error))?;
                    program.declarations.push(Declaration::Policy(core));
                    policies.push(policy);
                }
                TopDecl::Require(require) => {
                    in_force.extend(require.policies.iter().cloned());
                    for control in self.closed(&require.control, program, instances) {
                        program.declarations.push(Declaration::Require(RequireDecl {
                            control,
                            policies: require.policies.clone(),
                            line: require.line,
                        }));
                    }
                }
                TopDecl::Resource(source, _) => {
                    in_force.extend(source.keeps.iter().cloned());
                    for declaration in &mut program.declarations {
                        if let Declaration::Resource(resource) = declaration
                            && resource.name == source.name
                        {
                            resource.keeps = source.keeps.clone();
                        }
                    }
                }
                _ => {}
            }
        }
        for policy in &policies {
            self.warn_of_policy(policy, &in_force);
        }
        Ok(())
    }

    /// [U32].
    fn warn_of_policy(&mut self, policy: &SurfacePolicy, in_force: &[String]) {
        let mut warn = |line: u32, message: String| {
            self.warnings.push(Warning {
                control: policy.name.clone(),
                line,
                clause: "U32",
                message,
            });
        };
        if !policy.public && !in_force.contains(&policy.name) {
            warn(
                policy.line,
                "nothing requires this policy or keeps it".to_string(),
            );
        }
        for (index, state) in policy.states.iter().enumerate().skip(1) {
            let led_to = policy
                .states
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .flat_map(|(_, other)| &other.lines)
                .any(|line| match &line.rule {
                    SurfaceRule::Steps { steps, .. } => steps.iter().any(
                        |step| matches!(&step.target, Target::State(name) if *name == state.name),
                    ),
                    _ => false,
                });
            if !led_to {
                warn(
                    state.line,
                    format!("no line leads to the state `{}`", state.name),
                );
            }
        }
    }

    /// The controls of the closed program that `name` stands for: itself, or
    /// each instance of a generic control.
    fn closed(
        &self,
        name: &str,
        program: &Program,
        instances: &generics::Instances,
    ) -> Vec<String> {
        let generic = self
            .controls
            .get(name)
            .is_some_and(|control| !control.generics.is_empty());
        if !generic {
            return vec![name.to_string()];
        }
        let aliases = instances.aliases();
        let made = aliases.get(name).map_or(&[][..], |made| &made[..]);
        program
            .declarations
            .iter()
            .filter_map(|declaration| match declaration {
                Declaration::Control(control) => Some(&control.name),
                _ => None,
            })
            .filter(|control| made.contains(control))
            .cloned()
            .collect()
    }

    fn elaborate_policy(
        &mut self,
        policy: &SurfacePolicy,
        program: &Program,
        instances: &generics::Instances,
    ) -> Result<PolicyDecl, Error> {
        let mut states = Vec::with_capacity(policy.states.len());
        for state in &policy.states {
            let mut lines = Vec::new();
            for SurfaceLine { rule, line } in &state.lines {
                let line = *line;
                let (event, steps) = match rule {
                    SurfaceRule::Effect(effect) => {
                        let rule = PolicyRule::Effect(effect.clone());
                        lines.push(PolicyLine { rule, line });
                        continue;
                    }
                    SurfaceRule::Exit(alternative) => {
                        let rule = PolicyRule::Exit(alternative.clone());
                        lines.push(PolicyLine { rule, line });
                        continue;
                    }
                    SurfaceRule::Forbidden(event) => {
                        self.policy_contract(event, line)?;
                        (event, None)
                    }
                    SurfaceRule::Steps { event, steps, .. } => {
                        let (contract, faults) = self.policy_contract(event, line)?;
                        let steps =
                            self.policy_steps(event, steps, &contract, faults, &state.name, line)?;
                        (event, Some(steps))
                    }
                };
                for operation in self.closed(&event.event.operation, program, instances) {
                    let event = PolicyEvent {
                        operation,
                        ..event.event.clone()
                    };
                    let rule = match &steps {
                        None => PolicyRule::Forbidden(event),
                        Some(steps) => PolicyRule::Steps(event, steps.clone()),
                    };
                    lines.push(PolicyLine { rule, line });
                }
            }
            states.push(PolicyState {
                name: state.name.clone(),
                lines,
                line: state.line,
            });
        }
        Ok(PolicyDecl {
            name: policy.name.clone(),
            public: policy.public,
            subject: policy.subject.clone(),
            states,
            line: policy.line,
        })
    }

    /// The contract of the operation that a line speaks of, and whether its
    /// signature says `faults`.
    fn policy_contract(
        &mut self,
        event: &SurfaceEvent,
        line: u32,
    ) -> Result<(ResolvedContract, bool), Error> {
        let name = &event.event.operation;
        if let Some(control) = self.controls.get(name) {
            let faults = control.faults;
            return Ok((self.ensure_contract(name, line)?, faults));
        }
        if name == BuiltinOp::Emit.name() {
            let done = crate::syntax::Alternative {
                name: "done".to_string(),
                fields: Vec::new(),
                condition: None,
            };
            return Ok((
                ResolvedContract {
                    own_alternatives: vec![done.name.clone()],
                    alternatives: vec![done],
                    groups: Vec::new(),
                },
                false,
            ));
        }
        let what = if self.boundaries.contains_key(name) {
            "is a named boundary"
        } else {
            "is no control of the program"
        };
        fail(
            line,
            "U30",
            format!(
                "`{}` {what}: a policy names controls and `emit`",
                event.written
            ),
        )
    }

    /// The steps of a line with each group replaced by its alternatives, in
    /// the order of the contract, and `fault` last.
    fn policy_steps(
        &self,
        event: &SurfaceEvent,
        steps: &[SurfaceStep],
        contract: &ResolvedContract,
        faults: bool,
        state: &str,
        line: u32,
    ) -> Result<Vec<PolicyStep>, Error> {
        let operation = &event.written;
        let own = |name: &str| {
            steps
                .iter()
                .find(|step| !step.is_group && step.alternative == name)
        };
        for (index, step) in steps.iter().enumerate() {
            let name = &step.alternative;
            if steps[..index]
                .iter()
                .any(|other| other.is_group == step.is_group && other.alternative == *name)
            {
                return fail(step.line, "U30", format!("`{name}` is listed twice"));
            }
            if step.is_group {
                if !contract.groups.contains(name) {
                    return fail(
                        step.line,
                        "U30",
                        format!("`{operation}` does not include an outcome group `{name}`"),
                    );
                }
                if self.outcomes[name].iter().all(|a| own(&a.name).is_some()) {
                    return fail(
                        step.line,
                        "U30",
                        format!("every alternative of `…{name}` has a step of its own"),
                    );
                }
            } else if name == "fault" {
                if !faults {
                    return fail(
                        step.line,
                        "U30",
                        format!("the signature of `{operation}` does not say `faults`"),
                    );
                }
            } else if contract.alternatives.iter().all(|a| a.name != *name) {
                return fail(
                    step.line,
                    "U30",
                    format!("`{name}` is no alternative of `{operation}`"),
                );
            }
        }
        let names = contract.alternatives.iter().map(|a| a.name.as_str());
        names
            .chain(faults.then_some("fault"))
            .map(|name| {
                let covers = |step: &&SurfaceStep| {
                    step.is_group
                        && self.outcomes[&step.alternative]
                            .iter()
                            .any(|a| a.name == name)
                };
                let Some(step) = own(name).or_else(|| steps.iter().find(covers)) else {
                    return fail(
                        line,
                        "U30",
                        format!("the line for `{operation}` does not say where `{name}` leads"),
                    );
                };
                Ok(PolicyStep {
                    alternative: name.to_string(),
                    target: match &step.target {
                        Target::Stays => Some(state.to_string()),
                        Target::State(target) => Some(target.clone()),
                        Target::Forbidden => None,
                    },
                })
            })
            .collect()
    }
}

pub(super) fn format_require(require: &SurfaceRequire, lines: &mut FormatLines) {
    lines.mark(require.line);
    let named = require
        .head
        .format(format!("require {}", require.written), lines);
    let mut head = SignatureLines::new(lines, named);
    head.names(
        "satisfies",
        &require.policies,
        require.satisfies,
        &require.layouts,
    );
    head.finish();
}

pub(super) fn format_policy(policy: &SurfacePolicy, lines: &mut FormatLines) {
    lines.mark(policy.line);
    let keyword = if policy.public {
        "pub policy"
    } else {
        "policy"
    };
    let mut head = policy
        .head
        .format(format!("{keyword} {}", policy.name), lines);
    if let Some((name, resource)) = &policy.subject {
        head.push_str(&format!("({name}: {resource})"));
    }
    lines.push(head);
    for state in &policy.states {
        if state.blank_before {
            lines.push("│".to_string());
        }
        lines.mark(state.line);
        lines.push(format!("│ {}", state.name));
        format_lines(&state.lines, lines);
    }
    lines.push("╵".to_string());
}

/// A line of a state as it is printed: what stands before `: ` or ` → ⊥`,
/// and what stands after it.
struct Printed<'p> {
    head: String,
    rest: Option<String>,
    /// The steps where each has a line of its own.
    steps: &'p [SurfaceStep],
}

fn printed_step(step: &SurfaceStep, width: usize) -> String {
    let name = format!(
        "{}{}",
        if step.is_group { "…" } else { "" },
        step.alternative
    );
    match &step.target {
        Target::Stays => name,
        Target::State(target) => format!("{name:width$} → {target}"),
        Target::Forbidden => format!("{name:width$} → ⊥"),
    }
}

/// The lines of a state. Of neighbors that forbid an operation the arrows
/// stand below each other, and so do those of neighbors that forbid an
/// effect, and of neighbors that forbid an exit. Of neighbors that say on one
/// line where the alternatives lead these stand below each other, where all
/// of the lines fit so.
fn format_lines(rules: &[SurfaceLine], lines: &mut FormatLines) {
    let event = |event: &SurfaceEvent| match &event.event.subject {
        None => event.written.clone(),
        Some(PolicySubject {
            parameter: None,
            name,
        }) => format!("{}({name})", event.written),
        Some(PolicySubject {
            parameter: Some(parameter),
            name,
        }) => format!("{}({parameter}: {name})", event.written),
    };
    let width = lines.width();
    let count = |text: &str| text.chars().count();
    let mut printed: Vec<Printed> = rules
        .iter()
        .map(|line| {
            let forbids = |head: String| Printed {
                head,
                rest: Some("→ ⊥".to_string()),
                steps: &[],
            };
            match &line.rule {
                SurfaceRule::Forbidden(operation) => forbids(event(operation)),
                SurfaceRule::Effect(effect) => forbids(format!("uses {effect}")),
                SurfaceRule::Exit(None) => forbids("■".to_string()),
                SurfaceRule::Exit(Some(name)) => forbids(format!("■ {name}")),
                SurfaceRule::Steps {
                    event: operation,
                    steps,
                    vertical,
                } => {
                    let head = format!("{}:", event(operation));
                    let each: Vec<String> =
                        steps.iter().map(|step| printed_step(step, 0)).collect();
                    let rest = each.join(" │ ");
                    // `│ ├ `, the head, a space and the rest.
                    if *vertical || 5 + count(&head) + count(&rest) > width {
                        Printed {
                            head: event(operation),
                            rest: None,
                            steps,
                        }
                    } else {
                        Printed {
                            head,
                            rest: Some(rest),
                            steps: &[],
                        }
                    }
                }
            }
        })
        .collect();
    let mut start = 0;
    while start < printed.len() {
        let kind = |at: usize| {
            let on_one_line = printed[at].rest.is_some();
            (on_one_line, std::mem::discriminant(&rules[at].rule))
        };
        let end = (start..printed.len())
            .find(|&at| kind(at) != kind(start))
            .unwrap_or(printed.len());
        let run = &mut printed[start..end];
        let widest = run.iter().map(|line| count(&line.head)).max().unwrap_or(0);
        let fits = |line: &Printed| {
            let rest = line.rest.as_ref().map_or(0, |rest| count(rest));
            5 + widest + rest <= width
        };
        if run.iter().all(fits) {
            for line in run {
                line.head = format!("{:widest$}", line.head);
            }
        }
        start = end;
    }
    for (index, (line, source)) in printed.iter().zip(rules).enumerate() {
        let last = index + 1 == printed.len();
        lines.mark(source.line);
        let marker = if last { "└" } else { "├" };
        let rest = line.rest.as_ref().map(|rest| format!(" {rest}"));
        lines.push(format!(
            "│ {marker} {}{}",
            line.head,
            rest.unwrap_or_default()
        ));
        let widest = line
            .steps
            .iter()
            .filter(|step| !matches!(step.target, Target::Stays))
            .map(|step| count(&step.alternative) + usize::from(step.is_group))
            .max()
            .unwrap_or(0);
        for (index, step) in line.steps.iter().enumerate() {
            lines.mark(step.line);
            lines.push(format!(
                "│ {} {} {}",
                if last { " " } else { "│" },
                if index + 1 == line.steps.len() {
                    "└"
                } else {
                    "├"
                },
                printed_step(step, widest)
            ));
        }
    }
}
