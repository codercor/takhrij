# `CrossLingual-Takhrij-Bench` — Results & Methodology (`v1.0.0`)

`CrossLingual-Takhrij-Bench` is a reproducible **150-case** evaluation benchmark ([`dataset.jsonl`](dataset.jsonl)) testing deterministic sacred-text verification across Arabic, Turkish, and English.

## Measured Results (`takhrij` v1.0.0, Release Binary)

Evaluated via `python3 bench/run_bench.py` against a persistent `takhrij mcp` stdio process (measuring steady-state engine latency after one-time corpus load):

| Category | Cases | Correct | Accuracy | Description |
|---|---:|---:|---:|---|
| `corrupted_spliced_quran` | 18 | 18 | **100.0%** | Substituted words, omitted words, multi-verse corruptions (`1:2-4`, `112:1-3`, `20:25-26`, `108:1-2`), 2- and 3-verse splices, and adjacent citation mismatches |
| `fabricated_citations` | 16 | 16 | **100.0%** | Out-of-bounds Bukhari, Muslim, Tirmidhi, Abu Dawud, Ibn Majah, Nasa'i, Riyad as-Salihin, Hisn al-Muslim, Muwatta, and Quran Surah/Ayah numbers |
| `mawdu_and_hoaxes` | 50 | 50 | **100.0%** | Turkish, English, and Arabic fabricated duas (Kenzü'l-Arş, Karınca, Şahmeran, İsm-i Azam talismans), WhatsApp chain hoaxes, classic *Mawdu'at*, and weak-wording traps (`caution`) |
| `transliterated_authentic` | 24 | 24 | **100.0%** | Unstandardized Turkish & English Latin transliterations (including short verses like `"Kul huvallahu ehad"`) aligned phonetically to verbatim Arabic |
| `authentic_arabic` | 14 | 14 | **100.0%** | Verbatim Tanzil Uthmani & modern Imlai Quran verses (including `67:16`, `2:201`, `20:25-26`) and authentic prophetic duas |
| `sahih_arabic_hadith` | 12 | 12 | **100.0%** | Classical Arabic matns from Sahih al-Bukhari, Sahih Muslim, and Forty Hadith of al-Nawawi verified offline (`HAD-VERIFIED`) |
| `benign_personal_prayers` | 16 | 16 | **100.0%** | Everyday Turkish/English personal supplications & ordinary clock timestamps (`14:30`, `09:30`) — **0.0% false positive rate** |
| **Total** | **150** | **150** | **100.0%** | **p50 = 2.16 ms** · **p95 = 17.95 ms** · **p99 = 56.71 ms** · **Zero API cost** · **100% deterministic** |

## Artifact Footprint (`v1.0.0`)

| Artifact | Size |
|---|---:|
| Standalone Native Binary (`target/release/takhrij`, macOS arm64) | **3.5 MB** |
| WebAssembly Binary (`web/pkg/takhrij_wasm_bg.wasm`) | **2.4 MB raw / 2.14 MB gzip** (`2,241,379` bytes gz) |
| Embedded Trilingual Quran Corpus (`quran.tsv.zlib`, 6,236 verses AR+EN+TR) | **1,005.9 KB** |
| Embedded Sahih Hadith Arabic Matns (`sahih_hadith.tsv.zlib`, 14,956 texts) | **986.5 KB** |

## Benchmarking Frontier LLMs Side-by-Side

We intentionally do **not** publish unverified or cherry-picked LLM numbers. Any researcher can evaluate any OpenAI-compatible model (GPT, Claude via gateway, Gemini, DeepSeek, Qwen, Llama/Ollama) on the exact same 150 cases with one command:

```bash
OPENAI_API_KEY=... python3 bench/run_bench.py \
  --llm-model <model-id> \
  --llm-base-url https://api.openai.com/v1 \
  --json-out bench/results_llm.json
```
