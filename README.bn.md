<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="HOLO Archiver-এর লোগো" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**একটি ওপেন আর্কাইভার যা ফাইল সংকুচিত করে, ফোল্ডারের মতো খোলে এবং ক্ষতি থেকে নিজেই সেরে ওঠে। সম্পূর্ণ অফলাইনে চলে।**

[![সংস্করণ](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![লাইসেন্স AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
![প্ল্যাটফর্ম](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · [Español](README.es.md) · [العربية](README.ar.md) · [Français](README.fr.md) · **বাংলা** · [Português](README.md)

[ওয়েবসাইট](https://pedrovitor-dev.github.io/HOLO-Archiver/bn/) · [ডাউনলোড](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [ডকুমেন্টেশন](docs/README.md#বাংলা) · [অবদান রাখুন](CONTRIBUTING.md)

</div>

> এটি যন্ত্র-অনুবাদ, মাতৃভাষীর পর্যালোচনা বাকি। ওয়েবসাইট, কমান্ড লাইন, HOLO Studio, এক্সপ্লোরার মেনু ও পুনঃকম্পাইল করা গেমের মেনু বাংলায় পাওয়া যায়; প্রযুক্তিগত ডকুমেন্টেশন পর্তুগিজে। [ভাষা](docs/i18n.md)

## এটি কী করে

- **ক্ষতি থেকে পুনরুদ্ধার।** সর্বোচ্চ 2 MiB-এর প্রতিটি গ্রুপে RaptorQ মেরামত চিহ্ন থাকে। *সাধারণ* সুরক্ষা প্রতিটি গ্রুপের প্রায় 10% এবং *উচ্চ* সুরক্ষা প্রায় 33% পুনর্গঠন করতে পারে। তালিকা দুই কপিতে রাখা হয়। `heal` একটি মেরামত করা কপি লেখে এবং `salvage` যা এখনও অক্ষত আছে সব রপ্তানি করে।
- **যাচাইকৃত অখণ্ডতা।** `.holo`-এর প্রতিটি খণ্ড BLAKE3 দিয়ে যাচাই হয়। HOLO হয় মূলের হুবহু বাইট ফেরত দেয়, নয়তো সমস্যার কথা জানায়। ক্ষতিগ্রস্ত ফাইলকে কখনো ঠিক বলে দেয় না।
- **ফোল্ডারের মতো খোলে।** Windows-এর HOLO Studio আর্কাইভকে ট্রি, কলাম এবং লেখা, ছবি, ভিডিও ও অডিওর প্রিভিউসহ দেখায়। সব বের না করে শুধু দরকারি খণ্ডগুলো পড়ে।
- **ড্রাইভ হিসেবে মাউন্ট।** ভিডিও, নথি ও SQLite ডেটাবেস সরাসরি ভার্চুয়াল ড্রাইভ থেকে খুলুন। Windows-এ Studio WinFsp ব্যবহার করে। কমান্ড লাইন WinFsp বা FUSE দিয়ে [সম্পাদনাযোগ্য মাউন্ট](docs/cli.md#editar-pela-unidade) দেয়।
- **আর্কাইভের ভেতরে খোঁজ।** হুবহু লেখা খোঁজা, এবং ধারণাভিত্তিক অফলাইন অর্থপূর্ণ খোঁজ, যার ঐচ্ছিক সূচি `.holo`-এর ভেতরেই থাকে।
- **অভিযোজিত সংকোচন।** FastCDC ও ডুপ্লিকেট বাদ দেওয়া, কাছাকাছি খণ্ডের মধ্যে ডেল্টা, অভিধানসহ Zstd এবং পরিসংখ্যানভিত্তিক পূর্বাভাসসহ গাণিতিক কোডার। ইঞ্জিন প্রতিটি খণ্ডের জন্য সেরা পথ বেছে নেয়।
- **অন্য কম্প্রেসরের আর্কাইভ।** Studio-তে ZIP, 7z, RAR ও TAR.GZ খুলুন, দেখুন, পরীক্ষা করুন ও বের করুন। কমান্ড লাইন ZIP ও 7z-এ রপ্তানিও করে, ভলিউমে ভাগ করেও। [ফরম্যাট](docs/compatibilidade.md)
- **একই আর্কাইভে ইতিহাস।** ক্রমিক স্ন্যাপশট যোগ করুন এবং প্রতিটি ফোল্ডারের পূর্ণ কপি না রেখেই পুরোনো সংস্করণ ফিরিয়ে আনুন। [স্ন্যাপশট](docs/snapshots.md)
- **Windows-এর সঙ্গে যুক্ত।** এক্সপ্লোরারের **HOLO** সাবমেনু সংকোচনের জানালা এবং পুরো নির্বাচনের জন্য একটি দ্রুত কাজ দেয়। Windows 11-এ এটি **আরও বিকল্প দেখান**-এর ভেতরে।

**আকার নিয়ে:** আমাদের মাপা বেশিরভাগ ফাইল ধরনে RAR এখনও ছোট আর্কাইভ তৈরি করে। লক্ষ্য হলো সুরক্ষা বজায় রেখে লেখা, কোড ও লগে অন্তত 25% ছোট হওয়া। হারসহ সব পরিমাপ [Desempenho contra o RAR](docs/desempenho-contra-rar.md)-এ প্রকাশ্য।

## দ্রুত শুরু

Windows-এর জন্য `HOLO-Studio-Setup.exe`, অথবা Windows x64, Linux x64 বা Apple Silicon macOS-এর জন্য `holo` কমান্ড লাইন প্যাকেজ ডাউনলোড করুন। প্রতিটি প্রকাশিত ফাইলের সঙ্গে ডাউনলোড যাচাইয়ের জন্য একটি `.sha256` থাকে। [ওয়েবসাইট](https://pedrovitor-dev.github.io/HOLO-Archiver/bn/#download) · [সর্বশেষ সংস্করণ](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documents documents.holo        # সাধারণ সুরক্ষায় সংকুচিত করুন
holo list documents.holo --long           # বের না করে তালিকা দেখুন
holo search documents.holo "চালান"         # আর্কাইভের ভেতরে খুঁজুন
holo verify documents.holo                # অখণ্ডতা যাচাই করুন
holo heal documents.holo repaired.holo    # মেরামত করা কপি লিখুন
holo language set bn                      # কমান্ড লাইনের বার্তা বাংলায়
```

সোর্স থেকে তৈরি করতে [Rust](https://rustup.rs) ইনস্টল করে `cargo build --locked --release` চালান।

## বাইনারি বিশ্লেষণ ও গেম পোর্ট

Reverse Engine কমান্ড লাইন বা Studio থেকে বাইনারি ও গেম কনটেইনার পরীক্ষা করে, `.holo`-এর ভেতরের এন্ট্রিসহ। Windows x64-এ **পুনরায় কম্পাইল** উইজার্ড আপনার নিজের মূল ROM দিয়ে **Game Boy Advance** ও **Nintendo 64**-এর জন্য অফলাইন প্রোগ্রাম তৈরি করে, যাতে আছে নিজের মতো মেনু, বদলানো যায় এমন নিয়ন্ত্রণ, অডিওসহ 4× দ্রুত চালানো এবং 12টি সেভ স্লট। [Reverse Engine](docs/REVERSE_ENGINE.md)

## অবদান রাখুন

নিজের ফোল্ডার দিয়ে পরীক্ষা করে আকার ও গতি জানানো কোড লেখার মতোই মূল্যবান। Rust (ইঞ্জিন), C#/WPF (Studio), ডকুমেন্টেশন, অনুবাদ ও ডিজাইনে সাহায্য স্বাগত। বাংলা আপনার মাতৃভাষা হলে এই পাতা ও ওয়েবসাইটের অনুবাদ পর্যালোচনা অনেক কাজে লাগবে। [অবদানের নির্দেশিকা](CONTRIBUTING.md) ও [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue) লেবেল দিয়ে শুরু করুন এবং [আচরণবিধি](CODE_OF_CONDUCT.md) মেনে চলুন। নিরাপত্তা দুর্বলতার খবর [নিরাপত্তা নীতি](SECURITY.md) অনুযায়ী গোপনে জানান।

## লাইসেন্স

[GNU Affero General Public License v3.0 only](LICENSE)। যে পরিবর্তিত সংস্করণ বিতরণ করা হয় বা নেটওয়ার্কে অন্যদের দেওয়া হয়, সেগুলোকে একই লাইসেন্স রাখতে এবং সোর্স কোড প্রকাশ করতে হবে। 1.1.2 পর্যন্ত সংস্করণগুলো GPL-3.0-only-এর অধীনে প্রকাশিত হয়েছিল।
