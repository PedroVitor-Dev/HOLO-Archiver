// SPDX-License-Identifier: GPL-2.0-or-later
#include "video.hpp"
#include <cstring>

namespace {
std::runtime_error video_error(const char* step) {
    return std::runtime_error(std::string(step) + ": " + SDL_GetError());
}
}

void Video::open(const char* title, bool hidden, bool vsync, bool linear, bool wide) {
    window = SDL_CreateWindow(title, wide ? 960 : 800, wide ? 540 : 600,
        SDL_WINDOW_RESIZABLE | (hidden ? SDL_WINDOW_HIDDEN : 0));
    if (!window || !(renderer = SDL_CreateRenderer(window, nullptr)))
        throw video_error("Nintendo 64 video");
    configure(vsync, linear, wide);
}

void Video::configure(bool vsync, bool linear, bool wide) {
    scale = linear ? SDL_SCALEMODE_LINEAR : SDL_SCALEMODE_NEAREST;
    if (texture && !SDL_SetTextureScaleMode(texture, scale)) throw video_error("Nintendo 64 texture scale");
    SDL_SetRenderVSync(renderer, vsync ? 1 : 0);
    if (!SDL_SetRenderLogicalPresentation(renderer, wide ? 960 : 800, wide ? 540 : 600,
            SDL_LOGICAL_PRESENTATION_LETTERBOX))
        throw video_error("Nintendo 64 aspect ratio");
}

Video::~Video() {
    if (texture) SDL_DestroyTexture(texture);
    if (renderer) SDL_DestroyRenderer(renderer);
    if (window) SDL_DestroyWindow(window);
}

void Video::receive(const void* data, unsigned w, unsigned h, size_t pitch, retro_pixel_format format) {
    if (!data || data == RETRO_HW_FRAME_BUFFER_VALID || !w || !h || w > max_width || h > max_height) return;
    size_t stride = format == RETRO_PIXEL_FORMAT_XRGB8888 ? 4 : 2;
    if (pitch < w * stride) return;
    pixels.resize(size_t(w) * h * 4);
    const auto* rows = static_cast<const uint8_t*>(data);
    for (unsigned y = 0; y < h; ++y) {
        for (unsigned x = 0; x < w; ++x) {
            uint32_t word = 0;
            std::memcpy(&word, rows + y * pitch + x * stride, stride);
            auto* rgba = &pixels[4 * (size_t(y) * w + x)];
            if (format == RETRO_PIXEL_FORMAT_XRGB8888) {
                rgba[0] = uint8_t(word >> 16);
                rgba[1] = uint8_t(word >> 8);
                rgba[2] = uint8_t(word);
            } else {
                bool rgb565 = format == RETRO_PIXEL_FORMAT_RGB565;
                unsigned green = rgb565 ? 63 : 31;
                rgba[0] = uint8_t(((word >> (rgb565 ? 11 : 10)) & 31) * 255 / 31);
                rgba[1] = uint8_t(((word >> 5) & green) * 255 / green);
                rgba[2] = uint8_t((word & 31) * 255 / 31);
            }
            rgba[3] = 255;
        }
    }
    width = w;
    height = h;
    ++frames;
    if (capture) sample_artwork();
}

void Video::sample_artwork() {
    // Favor a varied screen over fades and the blank frame between boot logos.
    std::array<bool, 512> colors{};
    unsigned score = 0;
    for (unsigned y = 0; y < height; y += std::max(1u, height / 24)) {
        for (unsigned x = 0; x < width; x += std::max(1u, width / 32)) {
            const auto* pixel = &pixels[4 * (size_t(y) * width + x)];
            unsigned color = (pixel[0] >> 5) << 6 | (pixel[1] >> 5) << 3 | (pixel[2] >> 5);
            if (!colors[color]) { colors[color] = true; ++score; }
        }
    }
    if (score < 2 || score <= best_score) return;
    best = pixels;
    best_score = score;
    best_width = width;
    best_height = height;
}

void Video::present() {
    if (!renderer || !width || !height) return;
    if (!texture || width != texture_width || height != texture_height) {
        if (texture) SDL_DestroyTexture(texture);
        texture = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_STREAMING, width, height);
        if (!texture || !SDL_SetTextureScaleMode(texture, scale)) throw video_error("Nintendo 64 texture");
        texture_width = width;
        texture_height = height;
    }
    if (!SDL_UpdateTexture(texture, nullptr, pixels.data(), int(width * 4))
            || !SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255) || !SDL_RenderClear(renderer)
            || !SDL_RenderTexture(renderer, texture, nullptr, nullptr) || !SDL_RenderPresent(renderer))
        throw video_error("Nintendo 64 frame");
}

bool Video::write_frame(const fs::path& destination, bool wide) const {
    if (best.empty()) return false;
    // Angrylion can deliver 640x240 even for a 4:3 frame.
    unsigned artwork_width = std::min(max_width, wide ? best_height * 16 / 9 : best_height * 4 / 3);
    std::ofstream file(destination, std::ios::binary);
    file << "P6\n" << artwork_width << ' ' << best_height << "\n255\n";
    for (unsigned y = 0; y < best_height; ++y) {
        for (unsigned x = 0; x < artwork_width; ++x) {
            size_t pixel = size_t(y) * best_width + x * best_width / artwork_width;
            file.write(reinterpret_cast<const char*>(best.data() + 4 * pixel), 3);
        }
    }
    return bool(file);
}

void Video::full_screen() {
    if (SDL_SetWindowFullscreen(window, !fullscreen)) fullscreen = !fullscreen;
}
