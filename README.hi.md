<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="HOLO Archiver का लोगो" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**एक ओपन आर्काइवर जो फ़ाइलें संपीड़ित करता है, फ़ोल्डर की तरह खुलता है और नुकसान से खुद उबर जाता है। पूरी तरह ऑफ़लाइन।**

[![संस्करण](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![लाइसेंस AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
![प्लेटफ़ॉर्म](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · **हिन्दी** · [Español](README.es.md) · [العربية](README.ar.md) · [Français](README.fr.md) · [বাংলা](README.bn.md) · [Português](README.md)

[वेबसाइट](https://pedrovitor-dev.github.io/HOLO-Archiver/hi/) · [डाउनलोड](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [दस्तावेज़](docs/README.md#हिन्दी) · [योगदान करें](CONTRIBUTING.md)

</div>

> यह मशीन अनुवाद है और मूल वक्ता की समीक्षा बाकी है। वेबसाइट, कमांड लाइन, HOLO Studio, एक्सप्लोरर मेनू और पुनःकंपाइल किए गए गेम के मेनू हिन्दी में उपलब्ध हैं; तकनीकी दस्तावेज़ पुर्तगाली में हैं। [भाषाएँ](docs/i18n.md)

## यह क्या करता है

- **नुकसान से बहाली।** 2 MiB तक के हर समूह में RaptorQ मरम्मत चिह्न होते हैं। *सामान्य* सुरक्षा हर समूह का लगभग 10% और *उच्च* सुरक्षा लगभग 33% दोबारा बना सकती है। सूची दो प्रतियों में सहेजी जाती है। `heal` मरम्मत की हुई प्रति लिखता है और `salvage` वह सब निर्यात करता है जो अब भी सही है।
- **सत्यापित अखंडता।** `.holo` का हर खंड BLAKE3 से जाँचा जाता है। HOLO या तो मूल के ठीक वही बाइट लौटाता है या समस्या बताता है। वह कभी खराब फ़ाइल को सही बताकर नहीं देता।
- **फ़ोल्डर की तरह खुलता है।** Windows के लिए HOLO Studio आर्काइव को ट्री, कॉलम और टेक्स्ट, फ़ोटो, वीडियो व ऑडियो के पूर्वावलोकन के साथ दिखाता है। वह सब कुछ निकाले बिना सिर्फ़ ज़रूरी खंड पढ़ता है।
- **ड्राइव के रूप में माउंट।** वीडियो, दस्तावेज़ और SQLite डेटाबेस सीधे वर्चुअल ड्राइव से खोलें। Windows पर Studio WinFsp का उपयोग करता है। कमांड लाइन WinFsp या FUSE के साथ [बदलने योग्य माउंट](docs/cli.md#editar-pela-unidade) देती है।
- **आर्काइव के अंदर खोज।** सटीक टेक्स्ट खोज, और अवधारणाओं पर आधारित ऑफ़लाइन अर्थपूर्ण खोज, जिसका वैकल्पिक इंडेक्स `.holo` में ही रहता है।
- **अनुकूली संपीड़न।** FastCDC और डुप्लिकेट हटाना, मिलते-जुलते खंडों के बीच डेल्टा, शब्दकोश के साथ Zstd और सांख्यिकीय पूर्वानुमान वाला अंकगणितीय कोडर। इंजन हर खंड के लिए सबसे अच्छा रास्ता चुनता है।
- **दूसरे कंप्रेसरों के आर्काइव।** Studio में ZIP, 7z, RAR और TAR.GZ खोलें, देखें, जाँचें और निकालें। कमांड लाइन ZIP और 7z में निर्यात भी करती है, वॉल्यूम में भी। [फ़ॉर्मेट](docs/compatibilidade.md)
- **उसी आर्काइव में इतिहास।** क्रमिक स्नैपशॉट जोड़ें और हर फ़ोल्डर की पूरी प्रति रखे बिना पुराने संस्करण बहाल करें। [स्नैपशॉट](docs/snapshots.md)
- **Windows में एकीकृत।** एक्सप्लोरर का **HOLO** उपमेनू संपीड़न विंडो और पूरे चयन के लिए एक त्वरित कार्य देता है। Windows 11 में यह **अधिक विकल्प दिखाएँ** में है।

**आकार के बारे में:** आज भी हमारे मापे गए ज़्यादातर फ़ाइल प्रकारों में RAR छोटे आर्काइव बनाता है। लक्ष्य है सुरक्षा बनाए रखते हुए टेक्स्ट, कोड और लॉग में कम से कम 25% छोटा होना। सभी माप, हार समेत, [Desempenho contra o RAR](docs/desempenho-contra-rar.md) में सार्वजनिक हैं।

## जल्दी शुरू करें

Windows के लिए `HOLO-Studio-Setup.exe`, या Windows x64, Linux x64 या Apple Silicon वाले macOS के लिए `holo` कमांड लाइन पैकेज डाउनलोड करें। हर प्रकाशित फ़ाइल के साथ डाउनलोड जाँचने के लिए `.sha256` होता है। [वेबसाइट](https://pedrovitor-dev.github.io/HOLO-Archiver/hi/#download) · [नवीनतम संस्करण](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documents documents.holo        # सामान्य सुरक्षा के साथ संपीड़ित करें
holo list documents.holo --long           # निकाले बिना सूची देखें
holo search documents.holo "चालान"         # आर्काइव के अंदर खोजें
holo verify documents.holo                # अखंडता जाँचें
holo heal documents.holo repaired.holo    # मरम्मत की हुई प्रति लिखें
holo language set hi                      # कमांड लाइन के संदेश हिन्दी में
```

स्रोत से बनाने के लिए [Rust](https://rustup.rs) इंस्टॉल करें और `cargo build --locked --release` चलाएँ।

## बाइनरी विश्लेषण और गेम पोर्ट

Reverse Engine कमांड लाइन या Studio से बाइनरी और गेम कंटेनर की जाँच करता है, `.holo` के अंदर की प्रविष्टियों समेत। Windows x64 पर **फिर से कंपाइल करें** विज़ार्ड आपकी अपनी मूल ROM से **Game Boy Advance** और **Nintendo 64** के लिए ऑफ़लाइन प्रोग्राम बनाता है, जिनमें अनुकूलन योग्य मेनू, बदले जा सकने वाले नियंत्रण, ऑडियो के साथ 4× तेज़ी और 12 सेव स्लॉट हैं। [Reverse Engine](docs/REVERSE_ENGINE.md)

## योगदान करें

अपने फ़ोल्डरों से परीक्षण करना और आकार व गति बताना कोड जितना ही कीमती है। Rust (इंजन), C#/WPF (Studio), दस्तावेज़, अनुवाद और डिज़ाइन में मदद का स्वागत है। अगर हिन्दी आपकी मातृभाषा है, तो इस पेज और वेबसाइट के अनुवाद की समीक्षा बहुत मदद करेगी। [योगदान गाइड](CONTRIBUTING.md) और [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue) लेबल से शुरू करें और [आचार संहिता](CODE_OF_CONDUCT.md) का पालन करें। सुरक्षा कमज़ोरियों की सूचना [सुरक्षा नीति](SECURITY.md) के अनुसार निजी रूप से दें।

## लाइसेंस

[GNU Affero General Public License v3.0 only](LICENSE)। जो संशोधित संस्करण वितरित किए जाएँ या नेटवर्क पर दूसरों को दिए जाएँ, उन्हें वही लाइसेंस रखना होगा और अपना स्रोत कोड प्रकाशित करना होगा। 1.1.2 तक के संस्करण GPL-3.0-only के तहत प्रकाशित हुए थे।
