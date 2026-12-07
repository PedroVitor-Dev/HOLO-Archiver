// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once

#include <windows.h>
#include <bcrypt.h>
#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <memory>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>

namespace fs = std::filesystem;
using Bytes = std::vector<uint8_t>;
using Digest = std::array<uint8_t, 32>;

inline std::string utf8(const fs::path& path) {
    auto value = path.u8string();
    return {value.begin(), value.end()};
}

inline Bytes read_file(const fs::path& path, size_t limit) {
    std::ifstream file(path, std::ios::ate | std::ios::binary);
    auto length = file.tellg();
    if (length < 0 || size_t(length) > limit)
        throw std::runtime_error("file unavailable or too large: " + utf8(path));
    Bytes bytes(static_cast<size_t>(length));
    file.seekg(0);
    if (!bytes.empty() && !file.read(reinterpret_cast<char*>(bytes.data()), length))
        throw std::runtime_error("file could not be read: " + utf8(path));
    return bytes;
}

inline void replace_file(const fs::path& path, std::span<const uint8_t> bytes) {
    auto temporary = path;
    temporary += L"." + std::to_wstring(GetCurrentProcessId()) + L".pending";
    try {
        std::ofstream file(temporary, std::ios::binary | std::ios::trunc);
        file.write(reinterpret_cast<const char*>(bytes.data()), bytes.size());
        file.close();
        if (!file || !MoveFileExW(temporary.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
            throw std::runtime_error("could not commit file: " + utf8(path));
    } catch (...) {
        std::error_code ignored;
        fs::remove(temporary, ignored);
        throw;
    }
}

inline Digest digest(std::span<const uint8_t> bytes) {
    BCRYPT_ALG_HANDLE algorithm{};
    Digest result{};
    if (BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, nullptr, 0) < 0)
        throw std::runtime_error("SHA-256 is unavailable");
    auto status = BCryptHash(algorithm, nullptr, 0,
        const_cast<uint8_t*>(bytes.data()), ULONG(bytes.size()), result.data(), ULONG(result.size()));
    BCryptCloseAlgorithmProvider(algorithm, 0);
    if (status < 0) throw std::runtime_error("hash calculation failed");
    return result;
}

inline std::string hex(Digest hash) {
    static constexpr char digits[] = "0123456789abcdef";
    std::string output;
    for (auto byte : hash) {
        output.push_back(digits[byte >> 4]);
        output.push_back(digits[byte & 15]);
    }
    return output;
}

inline void normalize_rom(Bytes& bytes) {
    if (bytes.size() < 0x1004 || bytes.size() % 4 != 0)
        throw std::runtime_error("invalid Nintendo 64 cartridge size");
    uint32_t magic = (uint32_t(bytes[0]) << 24) | (uint32_t(bytes[1]) << 16)
        | (uint32_t(bytes[2]) << 8) | bytes[3];
    switch (magic) {
    case 0x80371240: break;
    case 0x37804012:
        for (size_t i = 0; i < bytes.size(); i += 2) std::swap(bytes[i], bytes[i + 1]);
        break;
    case 0x40123780:
        for (size_t i = 0; i < bytes.size(); i += 4) {
            std::swap(bytes[i], bytes[i + 3]);
            std::swap(bytes[i + 1], bytes[i + 2]);
        }
        break;
    default: throw std::runtime_error("invalid Nintendo 64 cartridge header");
    }
}

// Resample before queueing so the device queue has the same wall-clock
// duration at any speed. Keep filter history through speed changes.
class PlaybackAudio {
public:
    ~PlaybackAudio() { if (stream) SDL_DestroyAudioStream(stream); }

    void open(int rate) {
        SDL_AudioSpec source{SDL_AUDIO_S16, 2, rate};
        stream = SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, &source, nullptr, nullptr);
        source_rate = rate;
        if (stream) SDL_ResumeAudioStreamDevice(stream);
    }

    bool well_buffered() const {
        return stream && SDL_GetAudioStreamQueued(stream) > source_rate / 5 * 4;
    }

    void speed(unsigned rate) {
        if (ratio == rate) return;
        ratio = rate;
        phase = 0;
        transition = previous;
        fade = 48;
        if (rate == 1) return;
        double total = 0;
        constexpr double pi = 3.14159265358979323846;
        double cutoff = 0.45 / rate;
        for (size_t i = 0; i < taps.size(); ++i) {
            double x = double(i) - double(taps.size() - 1) / 2;
            double window = 0.5 + 0.5 * std::cos(pi * x / (taps.size() / 2.0));
            taps[i] = float(window * std::sin(2 * pi * cutoff * x) / (pi * x));
            total += taps[i];
        }
        for (auto& tap : taps) tap = float(tap / total);
    }

    void feed(const int16_t* pcm, size_t frames) {
        if (frames > 65536) return;
        output.clear();
        for (size_t i = 0; i < frames; ++i) {
            std::array<float, 2> sample{float(pcm[2 * i]), float(pcm[2 * i + 1])};
            history[head] = sample;
            head = (head + 1) % history.size();
            if (++phase < ratio) continue;
            phase = 0;
            if (ratio != 1) {
                sample = {};
                for (size_t j = 0; j < taps.size(); ++j) {
                    auto pair = history[(head + j) % history.size()];
                    sample[0] += taps[j] * pair[0];
                    sample[1] += taps[j] * pair[1];
                }
            }
            if (fade) {
                float weight = float(--fade) / 48;
                for (size_t ch = 0; ch < sample.size(); ++ch)
                    sample[ch] += (transition[ch] - sample[ch]) * weight;
            }
            previous = sample;
            for (float value : sample) {
                int16_t audible = int16_t(std::clamp(value, -32768.0f, 32767.0f));
                output.push_back(audible);
                peak = std::max(peak, std::abs(int(audible)));
            }
        }
        frames_out += output.size() / 2;
        if (stream && !output.empty())
            SDL_PutAudioStreamData(stream, output.data(), int(output.size() * sizeof(int16_t)));
    }

    void clear() {
        if (stream) SDL_ClearAudioStream(stream);
        history = {};
        head = 0;
        phase = 0;
        fade = 0;
    }

    uint64_t frames_out = 0;
    int peak = 0;
private:
    SDL_AudioStream* stream{};
    int source_rate{};
    std::vector<int16_t> output;
    std::array<float, 24> taps{};
    std::array<std::array<float, 2>, 24> history{};
    std::array<float, 2> previous{}, transition{};
    size_t head = 0;
    unsigned ratio = 1, phase = 0, fade = 0;
};
