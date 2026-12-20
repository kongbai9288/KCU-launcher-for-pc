// 把 MC 翻译模型接进 Rust 启动器的参考实现（ONNX Runtime + SentencePiece）
// Cargo.toml:
//   ort = "2"                       # ONNX Runtime 绑定（默认下载预编译 runtime）
//   sentencepiece = "0.11"          # 纯 Rust 绑定，编译时静态链接 C++ 库
//   anyhow = "1"
//
// 资源文件（随启动器打包）：
//   assets/mc_mt/encoder_int8.onnx
//   assets/mc_mt/decoder_int8.onnx
//   assets/mc_mt/spm_en.model
//   assets/mc_mt/spm_zh.model
//
// 注意：模型是英→中单向，仅做 lang 文件里的短文本（物品名、提示语）翻译，
// 不要直接拿它翻长段落。

use anyhow::Result;
use ort::{session::Session, value::Value};
use sentencepiece::SentencePieceProcessor;

const BOS: i64 = 2;
const EOS: i64 = 3;

pub struct McTranslator {
    enc: Session,
    dec: Session,
    sp_en: SentencePieceProcessor,
    sp_zh: SentencePieceProcessor,
}

impl McTranslator {
    pub fn new(dir: &std::path::Path) -> Result<Self> {
        let enc = Session::builder()?
            .with_intra_threads(2)?
            .commit_from_file(dir.join("encoder_int8.onnx"))?;
        let dec = Session::builder()?
            .with_intra_threads(2)?
            .commit_from_file(dir.join("decoder_int8.onnx"))?;
        Ok(Self {
            enc,
            dec,
            sp_en: SentencePieceProcessor::open(dir.join("spm_en.model"))?,
            sp_zh: SentencePieceProcessor::open(dir.join("spm_zh.model"))?,
        })
    }

    /// 一条英文串 -> 中文串
    pub fn translate(&self, text: &str) -> Result<String> {
        let mut ids: Vec<i64> = vec![BOS];
        ids.extend(self.sp_en.encode(text)? .iter().map(|p| p.id as i64));
        ids.push(EOS);

        let src = Value::from_array(([1_usize, ids.len()], ids))?;
        let outputs = self.enc.run(ort::inputs!["src" => src]?)?;
        let mem = outputs["mem"].try_extract_tensor::<f32>()?.to_owned();
        let mask = outputs["mask"].try_extract_tensor::<i8>()?.to_owned();

        let mut tgt: Vec<i64> = vec![BOS];
        for _ in 0..64 {
            let t = Value::from_array(([1_usize, tgt.len()], tgt.clone()))?;
            let out = self.dec.run(ort::inputs![
                "tgt" => t,
                "mem" => Value::from_array(mem.clone())?,
                "mask" => Value::from_array(mask.clone())?
            ]?)?;
            let logits = out["logits"].try_extract_tensor::<f32>()?;
            let (best, _) = logits
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .unwrap();
            if best as i64 == EOS {
                break;
            }
            tgt.push(best as i64);
        }
        Ok(self.sp_zh.decode(&tgt[1..].iter().map(|&i| i as u32).collect::<Vec<_>>())?)
    }
}
