// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once

#include "support.hpp"
#include <libretro.h>
#include <cstdio>

inline SDL_Scancode scan_code(const std::string& name) {
    if (name == "Enter") return SDL_SCANCODE_RETURN;
    if (name == "LeftShift") return SDL_SCANCODE_LSHIFT;
    if (name == "RightShift") return SDL_SCANCODE_RSHIFT;
    if (name.starts_with("Numpad")) return SDL_GetScancodeFromName(("Keypad " + name.substr(6)).c_str());
    return SDL_GetScancodeFromName(name.c_str());
}

inline std::vector<std::string> split(const std::string& text, char separator = ',') {
    std::vector<std::string> values;
    size_t begin = 0;
    for (;;) {
        size_t cut = text.find(separator, begin);
        values.push_back(text.substr(begin, cut == std::string::npos ? cut : cut - begin));
        if (cut == std::string::npos) return values;
        begin = cut + 1;
    }
}

enum Action {
    A, B, Z, L, R, Start, Right, Left, Up, Down, CRight, CLeft, CUp, CDown,
    AnalogRight, AnalogLeft, AnalogUp, AnalogDown, ActionCount
};
constexpr size_t pad_count = AnalogRight;
constexpr auto default_keys = "X,Z,C,Q,E,Enter,Right,Left,Up,Down,L,J,I,K,D,A,W,S";

struct PadButton { const char* name; SDL_GamepadButton button; };
inline constexpr PadButton pad_buttons[] = {
    {"a", SDL_GAMEPAD_BUTTON_SOUTH}, {"b", SDL_GAMEPAD_BUTTON_EAST},
    {"x", SDL_GAMEPAD_BUTTON_WEST}, {"y", SDL_GAMEPAD_BUTTON_NORTH},
    {"back", SDL_GAMEPAD_BUTTON_BACK}, {"start", SDL_GAMEPAD_BUTTON_START},
    {"leftstick", SDL_GAMEPAD_BUTTON_LEFT_STICK}, {"rightstick", SDL_GAMEPAD_BUTTON_RIGHT_STICK},
    {"leftshoulder", SDL_GAMEPAD_BUTTON_LEFT_SHOULDER}, {"rightshoulder", SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER},
    {"dpup", SDL_GAMEPAD_BUTTON_DPAD_UP}, {"dpdown", SDL_GAMEPAD_BUTTON_DPAD_DOWN},
    {"dpleft", SDL_GAMEPAD_BUTTON_DPAD_LEFT}, {"dpright", SDL_GAMEPAD_BUTTON_DPAD_RIGHT}
};
inline constexpr const char* axis_buttons[] = {"lefttrigger", "righttrigger", "cright", "cleft", "cup", "cdown"};

inline bool pad_pressed(SDL_Gamepad* pad, const std::string& name) {
    if (!pad) return false;
    for (auto button : pad_buttons)
        if (name == button.name) return SDL_GetGamepadButton(pad, button.button);
    constexpr int threshold = 16000;
    if (name == "lefttrigger") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_LEFT_TRIGGER) > threshold;
    if (name == "righttrigger") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER) > threshold;
    if (name == "cright") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_RIGHTX) > threshold;
    if (name == "cleft") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_RIGHTX) < -threshold;
    if (name == "cup") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_RIGHTY) < -threshold;
    if (name == "cdown") return SDL_GetGamepadAxis(pad, SDL_GAMEPAD_AXIS_RIGHTY) > threshold;
    return false;
}

inline std::string pad_identity(SDL_JoystickID id) {
    char guid[33]{};
    SDL_GUIDToString(SDL_GetGamepadGUIDForID(id), guid, sizeof(guid));
    std::string identity(guid);
    if (const char* path = SDL_GetGamepadPathForID(id)) identity += path;
    return hex(digest({reinterpret_cast<const uint8_t*>(identity.data()), identity.size()}));
}

inline SDL_Gamepad* open_pad(const std::string& selection) {
    if (selection == "keyboard") return nullptr;
    int count = 0;
    auto ids = SDL_GetGamepads(&count);
    SDL_Gamepad* result = nullptr;
    for (int i = 0; i < count && !result; ++i)
        if (selection == "auto" || selection == pad_identity(ids[i]))
            result = SDL_OpenGamepad(ids[i]);
    SDL_free(ids);
    return result;
}

inline void print_gamepads() {
    int count = 0;
    auto ids = SDL_GetGamepads(&count);
    for (int i = 0; i < count; ++i) {
        const char* name = SDL_GetGamepadNameForID(ids[i]);
        auto label = std::string(name ? name : "Controle");
        for (auto& character : label)
            if (character == '\t' || character == '\r' || character == '\n') character = ' ';
        std::printf("gamepad\t%s\t%s\n", pad_identity(ids[i]).c_str(), label.c_str());
    }
    SDL_free(ids);
}

inline void capture_pad(const std::string& device) {
    using Pad = std::unique_ptr<SDL_Gamepad, decltype(&SDL_CloseGamepad)>;
    Pad pad(open_pad(device), SDL_CloseGamepad);
    if (!pad) return;
    std::vector<std::string> names;
    for (auto btn : pad_buttons) names.emplace_back(btn.name);
    for (auto axis : axis_buttons) names.emplace_back(axis);
    SDL_UpdateGamepads();
    std::vector<bool> held;
    for (const auto& name : names) held.push_back(pad_pressed(pad.get(), name));
    auto deadline = SDL_GetTicks() + 8000;
    while (SDL_GetTicks() < deadline && SDL_GamepadConnected(pad.get())) {
        SDL_UpdateGamepads();
        for (size_t i = 0; i < names.size(); ++i) {
            bool down = pad_pressed(pad.get(), names[i]);
            if (down && !held[i]) {
                std::printf("button\t%s\n", names[i].c_str());
                return;
            }
            held[i] = down;
        }
        SDL_Delay(8);
    }
}

class Controls {
public:
    ~Controls() { if (pad) SDL_CloseGamepad(pad); }

    bool uses(SDL_JoystickID id) const { return pad && SDL_GetGamepadID(pad) == id; }

    void release() {
        if (pad) SDL_CloseGamepad(pad);
        pad = nullptr;
        retry = 0;
    }

    void configure(const std::string& keys, const std::string& buttons, std::string selected, bool western) {
        auto names = split(keys);
        if (names.size() != keys_.size()) throw std::runtime_error("invalid Nintendo 64 keyboard map");
        for (size_t i = 0; i < names.size(); ++i) {
            keys_[i] = scan_code(names[i]);
            if (keys_[i] == SDL_SCANCODE_UNKNOWN) throw std::runtime_error("unsupported keyboard key");
        }
        auto defaults = western
            ? "a,b,lefttrigger,leftshoulder,rightshoulder,start,dpright,dpleft,dpup,dpdown,cright,cleft,cup,cdown"
            : "b,a,lefttrigger,leftshoulder,rightshoulder,start,dpright,dpleft,dpup,dpdown,cright,cleft,cup,cdown";
        buttons_ = split(buttons.empty() ? defaults : buttons);
        if (buttons_.size() != pad_count) throw std::runtime_error("invalid Nintendo 64 gamepad map");
        selection = std::move(selected);
    }

    void poll(bool focused) {
        if (pad && !SDL_GamepadConnected(pad)) {
            SDL_CloseGamepad(pad);
            pad = nullptr;
        }
        if (!pad && SDL_GetTicks() >= retry) {
            pad = open_pad(selection);
            retry = SDL_GetTicks() + 700;
        }
        state.fill(false);
        if (!focused) { stick.fill(0); return; }
        auto keyboard = SDL_GetKeyboardState(nullptr);
        for (size_t i = 0; i < keys_.size(); ++i)
            state[i] = keyboard[keys_[i]] || (i < pad_count && pad_pressed(pad, buttons_[i]));
        stick[0] = axis(pad, SDL_GAMEPAD_AXIS_LEFTX, AnalogLeft, AnalogRight);
        stick[1] = axis(pad, SDL_GAMEPAD_AXIS_LEFTY, AnalogUp, AnalogDown);
    }

    int16_t read(unsigned device, unsigned index, unsigned id) const {
        if (device == RETRO_DEVICE_ANALOG && id < 2) {
            if (index == RETRO_DEVICE_INDEX_ANALOG_LEFT) return stick[id];
            if (index == RETRO_DEVICE_INDEX_ANALOG_RIGHT)
                return id == 0 ? digital(CLeft, CRight) : digital(CUp, CDown);
        }
        if (device != RETRO_DEVICE_JOYPAD) return 0;
        uint16_t mask = 0;
        constexpr std::array<unsigned, 10> ids{
            RETRO_DEVICE_ID_JOYPAD_B, RETRO_DEVICE_ID_JOYPAD_Y,
            RETRO_DEVICE_ID_JOYPAD_L2, RETRO_DEVICE_ID_JOYPAD_L,
            RETRO_DEVICE_ID_JOYPAD_R, RETRO_DEVICE_ID_JOYPAD_START,
            RETRO_DEVICE_ID_JOYPAD_RIGHT, RETRO_DEVICE_ID_JOYPAD_LEFT,
            RETRO_DEVICE_ID_JOYPAD_UP, RETRO_DEVICE_ID_JOYPAD_DOWN
        };
        for (size_t i = 0; i < ids.size(); ++i)
            if (state[i]) mask |= uint16_t(1 << ids[i]);
        if (id == RETRO_DEVICE_ID_JOYPAD_MASK) return int16_t(mask);
        return id < 16 && ((mask >> id) & 1);
    }
private:
    int16_t digital(Action low, Action high) const {
        return int16_t((int(state[high]) - int(state[low])) * 32767);
    }
    int16_t axis(SDL_Gamepad* gamepad, SDL_GamepadAxis physical, Action low, Action high) const {
        if (state[low] || state[high]) return digital(low, high);
        return gamepad ? SDL_GetGamepadAxis(gamepad, physical) : 0;
    }
    SDL_Gamepad* pad{};
    uint64_t retry{};
    std::string selection = "auto";
    std::array<SDL_Scancode, ActionCount> keys_{};
    std::vector<std::string> buttons_;
    std::array<bool, ActionCount> state{};
    std::array<int16_t, 2> stick{};
};
