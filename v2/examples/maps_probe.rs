use std::io::Write;
use villanelle_v2::{fuzz,generate,host::Arithmetic,oracle,resolve,rng::{mix,Rng},typed::{self,FloatType,Type}};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let (a,b) = (args[1].parse::<u64>().unwrap(),args[2].parse::<u64>().unwrap());
    let mut counts=std::fs::File::create(&args[3]).unwrap();
    let probe=args.len()>4;
    for seed in a..=b {
        let tree=fuzz::program_in(seed,5);
        let source=tree.print();
        if let Some(directory) = std::env::var_os("PROGRAM_DIR") {
            std::fs::write(std::path::Path::new(&directory).join(format!("{seed}.core")), &source).unwrap();
        }
        let fingerprint=source.bytes().fold(0xcbf29ce484222325u64,|h,x|(h^u64::from(x)).wrapping_mul(0x100000001b3));
        let p=resolve::resolve(&tree).unwrap();
        let mut inserted=[0;4]; let mut read=[0;4]; let mut maps=[0;2];
        for (i,t) in ["f32","f64"].iter().enumerate(){maps[i]=source.matches(&format!("⇀ {t}")).count();}
        let mut changed=p.clone();
        for unit in changed.controls.iter_mut().filter_map(|c|c.body.as_mut())
            .chain(changed.boundaries.iter_mut().flat_map(|b|[&mut b.body,&mut b.contingency])){
           for stmt in unit.bodies.iter_mut().flat_map(|b|&mut b.statements){
              if let typed::Command::Decide{op_kind:typed::Operation::Builtin{op,..},arguments,..}=&mut stmt.command {
                  let ty=arguments.first().map(|arg|arg.ty());
                  if let Some(Type::Map(key,val))=ty.as_ref().map(Type::deref_type)
                      && let Type::Float(ft)=val.as_ref(){
                      let i=usize::from(*ft==FloatType::F64)*2+usize::from(matches!(key.as_ref(),Type::String));
                      match op {
                          typed::BuiltinOp::Insert=>{inserted[i]+=1;arguments[2]=typed::Expr::Float(typed::Float::new(-123.25),*ft);}
                          typed::BuiltinOp::Get|typed::BuiltinOp::EntryAt=>{read[i]+=1;}
                          _=>{}
                      }
                  }
              }
           }
        }
        writeln!(counts,"{seed} {fingerprint:016x} {} {} {:?} {:?}",maps[0],maps[1],inserted,read).unwrap();
        if !probe || inserted==[0;4]{continue}
        let mut rng=Rng::new(mix(&[seed,0x72756e73]));
        'scan: for (bits,config) in fuzz::configs(30_000){
           for (index,(entry,arguments)) in generate::entry_runs(&mut rng,&p,&config,8).into_iter().enumerate(){
              for host in 0..3 {
                 let host_seed=mix(&[seed,index as u64,host,u64::from(bits)]);
                 let run=|p:&typed::Program|oracle::run(p,&entry,arguments.clone(),&mut Arithmetic(fuzz::host_of(p,host_seed,5)),&config);
                 let orig=run(&p);let m=run(&changed);
                 if orig.end.to_string()!=m.end.to_string() || orig.trace!=m.trace{
                     println!("WITNESS {seed} {bits} {index} {host} entry={entry} args={arguments:?} end={} events={:?} mutant={} mutant-events={:?}", orig.end.to_string(),orig.trace.iter().map(ToString::to_string).collect::<Vec<_>>(), m.end.to_string(),m.trace.iter().map(ToString::to_string).collect::<Vec<_>>());
                     break 'scan
                 }
              }
           }
        }
    }
}
