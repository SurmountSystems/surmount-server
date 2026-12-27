//! CLI: put, get, verify, scrub, replicate, gc, rewrap.
//! Object tests live in the library. This binary names the Heartwood T1
//! subcommands so the dest package has a matching argv.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process;

use surmount_carbonado::{
    CarbonadoNode, DurableStore, HostSecret, LIVE_ZSTD_LEVEL, ObjectKind, ObjectMeta, ObjectRef,
    PutObject, check_namespace_acl, encode_with_level, hex_decode_32, hex_encode, load_host_secret,
};

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{e}");
        process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "usage: surmount-carbonado <put|get|verify|scrub|replicate|gc|rewrap> --data-dir DIR [--dry-run]"
        );
        process::exit(2);
    }
    let cmd = args.remove(0);
    let opts = parse_opts(&args)?;
    match cmd.as_str() {
        "put" => cmd_put(&opts).await,
        "get" => cmd_get(&opts).await,
        "verify" => cmd_verify(&opts).await,
        "scrub" => cmd_scrub(&opts).await,
        "replicate" => cmd_replicate(&opts).await,
        "rewrap" => cmd_rewrap(&opts).await,
        "gc" => cmd_gc(&opts).await,
        other => {
            eprintln!("unknown subcommand {other}");
            process::exit(2);
        }
    }
}

struct Opts {
    data_dir: Option<PathBuf>,
    peer_dir: Option<PathBuf>,
    namespace: String,
    kind: String,
    unix_user: String,
    writer_host: String,
    id: Option<String>,
    dry_run: bool,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut data_dir = None;
    let mut peer_dir = None;
    let mut namespace = "mail".to_string();
    let mut kind = "mail".to_string();
    let mut unix_user = "mail".to_string();
    let mut writer_host = "surmount-1".to_string();
    let mut id = None;
    let mut dry_run = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                i += 1;
                data_dir = Some(PathBuf::from(require_val(args, i, "--data-dir")?));
            }
            "--peer-dir" => {
                i += 1;
                peer_dir = Some(PathBuf::from(require_val(args, i, "--peer-dir")?));
            }
            "--namespace" => {
                i += 1;
                namespace = require_val(args, i, "--namespace")?.to_string();
            }
            "--kind" => {
                i += 1;
                kind = require_val(args, i, "--kind")?.to_string();
            }
            "--unix-user" => {
                i += 1;
                unix_user = require_val(args, i, "--unix-user")?.to_string();
            }
            "--writer-host" => {
                i += 1;
                writer_host = require_val(args, i, "--writer-host")?.to_string();
            }
            "--id" | "--hash" => {
                i += 1;
                id = Some(require_val(args, i, "--id")?.to_string());
            }
            "--dry-run" => dry_run = true,
            other => return Err(format!("unknown flag {other}")),
        }
        i += 1;
    }
    Ok(Opts {
        data_dir,
        peer_dir,
        namespace,
        kind,
        unix_user,
        writer_host,
        id,
        dry_run,
    })
}

fn require_val<'a>(args: &'a [String], i: usize, flag: &str) -> Result<&'a str, String> {
    args.get(i)
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} needs a value"))
}

fn require_dir(opts: &Opts) -> Result<&PathBuf, String> {
    opts.data_dir
        .as_ref()
        .ok_or_else(|| "missing --data-dir".into())
}

fn open_store(opts: &Opts) -> Result<DurableStore, String> {
    DurableStore::open(require_dir(opts)?).map_err(|e| e.to_string())
}

fn host_secret(opts: &Opts) -> Result<HostSecret, String> {
    load_host_secret(&opts.writer_host).map_err(|e| e.to_string())
}

fn read_stdin() -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    std::io::stdin()
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

fn kind_of(opts: &Opts) -> Result<ObjectKind, String> {
    ObjectKind::from_name(&opts.kind).map_err(|e| e.to_string())
}

fn ref_from_id(opts: &Opts) -> Result<ObjectRef, String> {
    let hex = opts
        .id
        .as_deref()
        .ok_or_else(|| "missing --id (ciphertext BLAKE3 hex)".to_string())?;
    let hash = hex_decode_32(hex).map_err(|e| e.to_string())?;
    Ok(ObjectRef {
        namespace: opts.namespace.clone(),
        ciphertext_blake3: hash,
        bao_root: [0u8; 32],
        manifest_blake3: [0u8; 32],
        len: 0,
    })
}

fn put_req(opts: &Opts, payload: Vec<u8>) -> Result<PutObject, String> {
    Ok(PutObject {
        namespace: opts.namespace.clone(),
        kind: kind_of(opts)?,
        payload,
        writer_host: opts.writer_host.clone(),
        epoch: 1,
        unix_user: opts.unix_user.clone(),
    })
}

async fn cmd_put(opts: &Opts) -> Result<(), String> {
    let store = open_store(opts)?;
    let writer = host_secret(opts)?;
    let payload = read_stdin()?;
    let req = put_req(opts, payload)?;
    check_namespace_acl(&req).map_err(|e| e.to_string())?;
    let obj = if let Some(peer) = &opts.peer_dir {
        let peer = DurableStore::open(peer).map_err(|e| e.to_string())?;
        let recipients = vec![writer.public()];
        let node = CarbonadoNode::normal(store, peer, writer, recipients);
        node.put(req).await.map_err(|e| e.to_string())?
    } else {
        let meta = ObjectMeta {
            namespace: req.namespace.clone(),
            kind: req.kind,
            writer_host: req.writer_host.clone(),
            epoch: req.epoch,
        };
        let recipients = vec![writer.public()];
        let sealed = encode_with_level(&req.payload, &recipients, &writer, &meta, LIVE_ZSTD_LEVEL)
            .map_err(|e| e.to_string())?;
        store
            .put_sealed(sealed, opts.namespace.clone())
            .await
            .map_err(|e| e.to_string())?
    };
    println!("{}", hex_encode(&obj.ciphertext_blake3));
    Ok(())
}

async fn cmd_get(opts: &Opts) -> Result<(), String> {
    let store = open_store(opts)?;
    let writer = host_secret(opts)?;
    let obj = ref_from_id(opts)?;
    let plain = store.get(&obj, &writer).await.map_err(|e| e.to_string())?;
    std::io::stdout()
        .write_all(&plain)
        .map_err(|e| e.to_string())?;
    Ok(())
}

async fn cmd_verify(opts: &Opts) -> Result<(), String> {
    let store = open_store(opts)?;
    let n = store.verify_all().await.map_err(|e| e.to_string())?;
    println!("verified {n} objects");
    Ok(())
}

async fn cmd_scrub(opts: &Opts) -> Result<(), String> {
    let store = open_store(opts)?;
    let n = store.scrub_all().await.map_err(|e| e.to_string())?;
    println!("scrubbed {n} objects");
    Ok(())
}

async fn cmd_replicate(opts: &Opts) -> Result<(), String> {
    let local = open_store(opts)?;
    let peer_path = opts
        .peer_dir
        .as_ref()
        .ok_or_else(|| "replicate needs --peer-dir".to_string())?;
    let peer = DurableStore::open(peer_path).map_err(|e| e.to_string())?;
    let writer = host_secret(opts)?;
    let recipients = vec![writer.public()];
    let node = CarbonadoNode::normal(local, peer, writer, recipients);
    let payload = read_stdin()?;
    let obj = node
        .put(put_req(opts, payload)?)
        .await
        .map_err(|e| e.to_string())?;
    println!("{}", hex_encode(&obj.ciphertext_blake3));
    Ok(())
}

async fn cmd_rewrap(opts: &Opts) -> Result<(), String> {
    let local = open_store(opts)?;
    let writer = host_secret(opts)?;
    let obj = ref_from_id(opts)?;
    let peer = if let Some(p) = &opts.peer_dir {
        DurableStore::open(p).map_err(|e| e.to_string())?
    } else {
        local.clone()
    };
    let new_recipients = vec![writer.public()];
    let node = CarbonadoNode::normal(local, peer, writer, new_recipients.clone());
    let host = node.writer();
    let new_obj = node
        .rewrap(&obj, host, &new_recipients)
        .await
        .map_err(|e| e.to_string())?;
    println!("{}", hex_encode(&new_obj.ciphertext_blake3));
    Ok(())
}

async fn cmd_gc(opts: &Opts) -> Result<(), String> {
    let store = open_store(opts)?;
    if opts.dry_run {
        let n = store.gc_dry_run_count().await.map_err(|e| e.to_string())?;
        println!("gc --dry-run: {n} collectable objects, none deleted");
        return Ok(());
    }
    let n = store.gc().await.map_err(|e| e.to_string())?;
    println!("gc: {n} objects collected");
    Ok(())
}
