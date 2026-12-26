use std::{env, error::Error, fs, hint::black_box, path::Path, time::Instant};
use template_pack::{Field, Model, Service, client, models};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn external(path: &Path, service: &Service) -> Result<String> {
    let engine = Engine::new(Config::default().consume_fuel(true));
    let module = Module::new(&engine, fs::read(path)?)?;
    let limits = StoreLimitsBuilder::new()
        .memory_size(8 << 20)
        .memories(1)
        .table_elements(4096)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|limits| limits);
    store.set_fuel(1_000_000)?;
    let instance = Linker::new(&engine).instantiate_and_start(&mut store, &module)?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or("missing memory")?;
    let reserve = instance.get_typed_func::<u32, u32>(&store, "reserve")?;
    let render = instance
        .get_typed_func::<(), u64>(&store, "render_service_v1")
        .map_err(|err| format!("expected render_service_v1: {err}"))?;
    let bytes = postcard::to_allocvec(service)?;
    let start = reserve.call(&mut store, bytes.len().try_into()?)?;
    memory.write(&mut store, start as usize, &bytes)?;
    let result = render.call(&mut store, ())?;
    let offset = result as u32 as usize;
    let len = (result >> 32) as usize;
    let output = memory
        .data(&store)
        .get(offset..)
        .and_then(|tail| tail.get(..len))
        .ok_or("invalid template output range")?;
    Ok(std::str::from_utf8(output)?.to_owned())
}

fn main() -> Result<()> {
    let service = Service {
        id: env::var("SERVICE_ID").unwrap_or_else(|_| "example#Catalog".into()),
        version: Some("2026-10-09".into()),
    };
    let model = Model {
        name: "GetItemInput",
        fields: &[
            Field {
                wire: "requestId",
                name: "request_id",
                ty: "Option<String>",
                optional: true,
            },
            Field {
                wire: "id",
                name: "id",
                ty: "String",
                optional: false,
            },
            Field {
                wire: "filters",
                name: "filters",
                ty: "Option<Vec<String>>",
                optional: true,
            },
        ],
    };
    let mut args = env::args_os().skip(1);
    let arg = args.next();
    if args.next().is_some() {
        return Err("usage: template-probe [client.wasm | --bench]".into());
    }
    let rendered = match arg {
        Some(flag) if flag == "--bench" => {
            const PAIRS: u32 = 100_000;
            let start = Instant::now();
            for _ in 0..PAIRS {
                black_box(client(black_box(&service)));
                black_box(models(black_box(&model)));
            }
            println!("{:?}/pair", start.elapsed() / PAIRS);
            return Ok(());
        }
        Some(path) => external(Path::new(&path), &service)?,
        None => client(&service),
    };
    println!("{}\n\n{}", rendered.trim_end(), models(&model).trim_end());
    Ok(())
}
