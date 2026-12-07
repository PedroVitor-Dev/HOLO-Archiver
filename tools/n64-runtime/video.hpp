// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once

#include "support.hpp"
#include <libretro.h>

class Video {
public:
    ~Video();
    void open(const char* title, bool hidden, bool vsync, bool linear, bool wide);
    void configure(bool vsync, bool linear, bool wide);
    void receive(const void* data, unsigned width, unsigned height, size_t pitch, retro_pixel_format format);
    void present();
    bool write_frame(const fs::path& destination, bool wide) const;
    void full_screen();

    SDL_Window* window{};
    uint64_t frames = 0;
    bool capture = false;
private:
    static constexpr unsigned max_width = 1920, max_height = 1440;
    SDL_Renderer* renderer{};
    SDL_Texture* texture{};
    SDL_ScaleMode scale = SDL_SCALEMODE_NEAREST;
    unsigned width{}, height{}, texture_width{}, texture_height{};
    unsigned best_width{}, best_height{}, best_score{};
    bool fullscreen = false;
    Bytes pixels, best;

    void sample_artwork();
};
