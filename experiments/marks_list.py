S='src/surface.rs'; R='src/resolve.rs'
B=[
("print-without-mark",[('src/syntax.rs',"if b.mutable.contains(&parameter.name) {","if false && b.mutable.contains(&parameter.name) {")]),
("text-forgets-mark",[('src/text.rs',"            if marked {\n                mutable.push(name.clone());\n            }\n","            let _ = (marked, &mut mutable);\n")]),
("contingency-never-mutable",[(R,"b2_builder.declare(&p.name, p.ty.clone(), header.mutable[ridx], b.line)?;","b2_builder.declare(&p.name, p.ty.clone(), false, b.line)?;")]),
("contingency-always-mutable",[(R,"b2_builder.declare(&p.name, p.ty.clone(), header.mutable[ridx], b.line)?;","b2_builder.declare(&p.name, p.ty.clone(), !matches!(p.ty, Type::Ref(..)), b.line)?;")]),
("contingency-by-its-own-position",[(R,"        for &ridx in retains_idx {\n            let p = &params[ridx];\n            b2_builder.declare(&p.name, p.ty.clone(), header.mutable[ridx], b.line)?;","        for (at, &ridx) in retains_idx.iter().enumerate() {\n            let p = &params[ridx];\n            b2_builder.declare(&p.name, p.ty.clone(), header.mutable[at], b.line)?;")]),
("work-always-mutable",[(R,"b1_builder.declare(&param.name, param.ty.clone(), mutable, b.line)?;","b1_builder.declare(&param.name, param.ty.clone(), mutable || true, b.line)?;")]),
("every-parameter-may-be-marked",[(S,"Ok(self.marked_parameters(clause, false)?.0)","Ok(self.marked_parameters(clause, true)?.0)")]),
("rails-forgets-mark",[(S,"            mutable: boundary.mutable.clone(),\n","            mutable: Vec::new(),\n")]),
("format-without-mark",[(S,"            parameter.name.insert(0, '~');","            let _ = &mut parameter.name;")]),
("format-breaks-at-the-name",[(S,"                written.name = started;\n","                let _ = started;\n")]),
]
