// SPDX-License-Identifier: GPL-2.0-or-later
#include "input.hpp"
#include "video.hpp"
#include <cstdarg>
#include <cstring>

namespace {
constexpr size_t max_rom_bytes = 128 * 1024 * 1024;
constexpr size_t max_state_bytes = 64 * 1024 * 1024;
constexpr std::array<uint8_t, 8> state_magic{'H','N','6','4','S','T','0','1'};
constexpr size_t state_header = state_magic.size() + 3 * Digest{}.size();

struct Sdl {
    explicit Sdl(SDL_InitFlags flags) {
        if (!SDL_Init(flags)) throw std::runtime_error(SDL_GetError());
    }
    ~Sdl() { SDL_Quit(); }
};

struct Core {
    HMODULE dll{};
    ~Core() { if (dll) FreeLibrary(dll); }

#define RETRO_FUNCTION(name) decltype(&retro_##name) name{};
    RETRO_FUNCTION(api_version)
    RETRO_FUNCTION(set_environment)
    RETRO_FUNCTION(set_video_refresh)
    RETRO_FUNCTION(set_audio_sample)
    RETRO_FUNCTION(set_audio_sample_batch)
    RETRO_FUNCTION(set_input_poll)
    RETRO_FUNCTION(set_input_state)
    RETRO_FUNCTION(init)
    RETRO_FUNCTION(deinit)
    RETRO_FUNCTION(get_system_info)
    RETRO_FUNCTION(get_system_av_info)
    RETRO_FUNCTION(set_controller_port_device)
    RETRO_FUNCTION(load_game)
    RETRO_FUNCTION(unload_game)
    RETRO_FUNCTION(run)
    RETRO_FUNCTION(serialize_size)
    RETRO_FUNCTION(serialize)
    RETRO_FUNCTION(unserialize)
    RETRO_FUNCTION(get_memory_data)
    RETRO_FUNCTION(get_memory_size)
#undef RETRO_FUNCTION

    void open(const fs::path& path) {
        auto absolute = fs::absolute(path);
        dll = LoadLibraryExW(absolute.c_str(), nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (!dll) throw std::runtime_error("could not load the local Windows x64 Mupen64Plus-Next core");
#define RETRO_MODULE(name) \
        name = reinterpret_cast<decltype(name)>(GetProcAddress(dll, "retro_" #name)); \
        if (!name) throw std::runtime_error("libretro core is missing retro_" #name);
        RETRO_MODULE(api_version)
        RETRO_MODULE(set_environment)
        RETRO_MODULE(set_video_refresh)
        RETRO_MODULE(set_audio_sample)
        RETRO_MODULE(set_audio_sample_batch)
        RETRO_MODULE(set_input_poll)
        RETRO_MODULE(set_input_state)
        RETRO_MODULE(init)
        RETRO_MODULE(deinit)
        RETRO_MODULE(get_system_info)
        RETRO_MODULE(get_system_av_info)
        RETRO_MODULE(set_controller_port_device)
        RETRO_MODULE(load_game)
        RETRO_MODULE(unload_game)
        RETRO_MODULE(run)
        RETRO_MODULE(serialize_size)
        RETRO_MODULE(serialize)
        RETRO_MODULE(unserialize)
        RETRO_MODULE(get_memory_data)
        RETRO_MODULE(get_memory_size)
#undef RETRO_MODULE
        retro_system_info info{};
        get_system_info(&info);
        if (api_version() != RETRO_API_VERSION || !info.library_name
                || std::string_view(info.library_name).find("Mupen64Plus-Next") == std::string_view::npos
                || info.need_fullpath)
            throw std::runtime_error("use the Mupen64Plus-Next libretro core");
    }
};

struct Options {
    fs::path rom, library, save, picture;
    std::string title, keys = default_keys, pad, controller = "auto", turbo_key = "Space";
    unsigned fps = 0, turbo = 4, frames = 90;
    bool western = false, vsync = true, linear = false, wide = false, status = false;
    bool graphical_probe = false, pause_menu = false;
};

template<class Char>
unsigned number(std::basic_string_view<Char> text, unsigned max) {
    unsigned value = 0;
    if (text.empty() || text.size() > 4) throw std::runtime_error("invalid numeric option");
    for (auto c : text) {
        if (c < '0' || c > '9') throw std::runtime_error("invalid numeric option");
        value = value * 10 + unsigned(c - '0');
    }
    if (value > max) throw std::runtime_error("numeric option is out of range");
    return value;
}

Options options(int argc, wchar_t** argv) {
    if (argc < 3) throw std::runtime_error("missing original Nintendo 64 cartridge");
    Options result;
    result.rom = argv[2];
    for (int i = 3; i < argc; ++i) {
        std::wstring_view flag = argv[i];
        if (flag == L"--status") { result.status = true; continue; }
        if (flag == L"--probe-video") { result.graphical_probe = true; continue; }
        if (flag == L"--holo-pause-menu") { result.pause_menu = true; continue; }
        if (++i == argc) throw std::runtime_error("missing option value");
        std::wstring_view value = argv[i];
        if (flag == L"--holo-library") result.library = value;
        else if (flag == L"--holo-save") result.save = value;
        else if (flag == L"--out") result.picture = value;
        else if (flag == L"--holo-title") result.title = utf8(value);
        else if (flag == L"--holo-keys") result.keys = utf8(value);
        else if (flag == L"--holo-pad-map") result.pad = utf8(value);
        else if (flag == L"--holo-controller") result.controller = utf8(value);
        else if (flag == L"--holo-layout") result.western = value == L"western";
        else if (flag == L"--holo-image") result.linear = value == L"linear";
        else if (flag == L"--holo-aspect") result.wide = value == L"wide";
        else if (flag == L"--holo-vsync") result.vsync = value == L"on";
        else if (flag == L"--holo-fps") result.fps = number(value, 144);
        else if (flag == L"--holo-turbo-key") result.turbo_key = utf8(value);
        else if (flag == L"--holo-turbo-speed") result.turbo = number(value, 4);
        else if (flag == L"--frames") result.frames = number(value, 900);
        else throw std::runtime_error("unknown N64 runtime option");
    }
    if (result.library.empty() || result.frames == 0 || result.turbo == 1)
        throw std::runtime_error("invalid N64 runtime configuration");
    if (result.title.empty()) result.title = utf8(result.rom.stem());
    return result;
}

class Session {
public:
    Session(Options settings, bool test) : opts(std::move(settings)), probe(test) {}
    ~Session() {
        if (loaded) core.unload_game();
        if (initialized) core.deinit();
        active = nullptr;
    }

    int run() {
        active = this;
        rom = read_file(opts.rom, max_rom_bytes);
        rom_hash = digest(rom);
        normalize_rom(rom);
        core_hash = digest(read_file(opts.library, max_rom_bytes));
        core.open(opts.library);
        auto data = opts.save.empty() ? fs::current_path() : fs::absolute(opts.save).parent_path();
        fs::create_directories(data / "system");
        system_path = utf8(data / "system");
        save_path = utf8(data);
        if (!probe || opts.graphical_probe)
            video.open(opts.title.c_str(), probe, !probe && opts.vsync, opts.linear, opts.wide);
        video.capture = !opts.picture.empty();
        controls.configure(opts.keys, opts.pad, opts.controller, opts.western);
        core.set_environment(environment);
        core.set_video_refresh(video_frame);
        core.set_audio_sample(audio_sample);
        core.set_audio_sample_batch(audio_batch);
        core.set_input_poll([] {});
        core.set_input_state(input_state);
        core.init();
        initialized = true;
        auto rom_path = utf8(fs::absolute(opts.rom));
        retro_game_info game{rom_path.c_str(), rom.data(), rom.size(), nullptr};
        if (!core.load_game(&game)) throw std::runtime_error("the Nintendo 64 core rejected this cartridge");
        loaded = true;
        for (unsigned port = 0; port < 4; ++port)
            core.set_controller_port_device(port, port == 0 ? RETRO_DEVICE_JOYPAD : RETRO_DEVICE_NONE);
        core.get_system_av_info(&av);
        if (!std::isfinite(av.timing.fps) || av.timing.fps < 20 || av.timing.fps > 144
                || !std::isfinite(av.timing.sample_rate) || av.timing.sample_rate < 8000 || av.timing.sample_rate > 192000)
            throw std::runtime_error("invalid clock reported by the N64 core");
        restore_battery();
        if (probe) return verify();
        audio.open(int(av.timing.sample_rate));
        if (opts.status) { std::puts("STATUS playing"); std::fflush(stdout); }
        play();
        flush_battery();
        return 0;
    }

private:
    Options opts;
    bool probe, initialized = false, loaded = false, stop = false, dynarec = false;
    static inline Session* active = nullptr;
    Video video;
    Controls controls;
    PlaybackAudio audio;
    Core core;
    retro_system_av_info av{};
    retro_pixel_format pixel_format = RETRO_PIXEL_FORMAT_0RGB1555;
    Bytes rom;
    Digest rom_hash{}, core_hash{}, battery_seen{};
    std::string system_path, save_path;

    static bool environment(unsigned command, void* data) {
        auto& run = *active;
        switch (command) {
        case RETRO_ENVIRONMENT_GET_CAN_DUPE:
            *static_cast<bool*>(data) = true;
            return true;
        case RETRO_ENVIRONMENT_GET_INPUT_BITMASKS:
            return true;
        case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
            *static_cast<bool*>(data) = false;
            return true;
        case RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY:
            *static_cast<const char**>(data) = run.system_path.c_str();
            return true;
        case RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY:
            *static_cast<const char**>(data) = run.save_path.c_str();
            return true;
        case RETRO_ENVIRONMENT_GET_LOG_INTERFACE:
            static_cast<retro_log_callback*>(data)->log = core_log;
            return true;
        case RETRO_ENVIRONMENT_SET_PIXEL_FORMAT: {
            auto format = *static_cast<const retro_pixel_format*>(data);
            if (format != RETRO_PIXEL_FORMAT_0RGB1555 && format != RETRO_PIXEL_FORMAT_RGB565
                    && format != RETRO_PIXEL_FORMAT_XRGB8888) return false;
            run.pixel_format = format;
            return true;
        }
        case RETRO_ENVIRONMENT_SET_GEOMETRY:
        case RETRO_ENVIRONMENT_SET_VARIABLES:
        case RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS:
            return true;
        case RETRO_ENVIRONMENT_GET_VARIABLE: {
            auto& variable = *static_cast<retro_variable*>(data);
            if (!variable.key) return false;
            auto key = std::string_view(variable.key);
            if (key == "mupen64plus-cpucore") variable.value = "dynamic_recompiler";
            else if (key == "mupen64plus-rdp-plugin") variable.value = "angrylion";
            else if (key == "mupen64plus-rsp-plugin") variable.value = "cxd4";
            else if (key == "mupen64plus-pak1") variable.value = "memory";
            else return false;
            return true;
        }
        case RETRO_ENVIRONMENT_SHUTDOWN:
            run.stop = true;
            return true;
        default: return false;
        }
    }

    static void core_log(retro_log_level level, const char* format, ...) {
        char message[1800]{};
        va_list args;
        va_start(args, format);
        std::vsnprintf(message, sizeof(message), format, args);
        va_end(args);
        if (std::strstr(message, "Dynamic Recompiler")) active->dynarec = true;
        if (level >= RETRO_LOG_WARN || active->probe)
            std::fputs(message, stderr);
    }

    static void video_frame(const void* data, unsigned w, unsigned h, size_t pitch) {
        active->video.receive(data, w, h, pitch, active->pixel_format);
    }
    static void audio_sample(int16_t l, int16_t r) {
        int16_t pair[]{l, r};
        active->audio.feed(pair, 1);
    }
    static size_t audio_batch(const int16_t* samples, size_t frames) {
        if (samples) active->audio.feed(samples, frames);
        return frames;
    }
    static int16_t input_state(unsigned port, unsigned device, unsigned index, unsigned id) {
        return port == 0 ? active->controls.read(device, index, id) : 0;
    }

    std::span<uint8_t> battery() {
        auto data = static_cast<uint8_t*>(core.get_memory_data(RETRO_MEMORY_SAVE_RAM));
        auto size = core.get_memory_size(RETRO_MEMORY_SAVE_RAM);
        return data && size && size <= 4 * 1024 * 1024 ? std::span<uint8_t>(data, size) : std::span<uint8_t>{};
    }
    void restore_battery() {
        auto data = battery();
        if (data.empty() || opts.save.empty()) return;
        if (fs::is_regular_file(opts.save)) {
            auto loaded = read_file(opts.save, 4 * 1024 * 1024);
            if (loaded.size() != data.size()) throw std::runtime_error("save RAM does not match the core");
            std::copy(loaded.begin(), loaded.end(), data.begin());
        }
        battery_seen = digest(data);
    }
    void flush_battery() {
        auto data = battery();
        if (data.empty() || opts.save.empty()) return;
        auto current = digest(data);
        if (current == battery_seen) return;
        replace_file(opts.save, data);
        battery_seen = current;
    }

    Bytes snapshot() const {
        auto size = core.serialize_size();
        if (!size || size > max_state_bytes) throw std::runtime_error("save state is unavailable");
        Bytes payload(size);
        if (!core.serialize(payload.data(), size)) throw std::runtime_error("save state could not be read from the core");
        return payload;
    }

    void slot(unsigned index, bool save) {
        auto path = opts.save;
        path.replace_extension(".f" + std::to_string(index) + ".n64state");
        if (save) {
            auto state = snapshot();
            auto checksum = digest(state);
            Bytes file;
            file.reserve(state.size() + state_header);
            auto append = [&](const auto& bytes) { file.insert(file.end(), bytes.begin(), bytes.end()); };
            append(state_magic); append(rom_hash); append(core_hash); append(checksum); append(state);
            replace_file(path, file);
        } else {
            auto file = read_file(path, max_state_bytes + state_header);
            if (file.size() <= state_header || file.size() - state_header != core.serialize_size()
                    || !std::equal(state_magic.begin(), state_magic.end(), file.begin())
                    || !std::equal(rom_hash.begin(), rom_hash.end(), file.begin() + state_magic.size())
                    || !std::equal(core_hash.begin(), core_hash.end(), file.begin() + state_magic.size() + rom_hash.size()))
                throw std::runtime_error("slot belongs to another game or core");
            std::span<const uint8_t> body(file.data() + state_header, file.size() - state_header);
            auto checksum = digest(body);
            if (!std::equal(checksum.begin(), checksum.end(), file.begin() + state_header - checksum.size()))
                throw std::runtime_error("save state checksum is invalid");
            if (!core.unserialize(body.data(), body.size()))
                throw std::runtime_error("the core refused the save state");
            audio.clear();
            if (auto ram = battery(); !ram.empty()) battery_seen = digest(ram);
        }
    }

    int verify() {
        for (unsigned i = 0; i < opts.frames && !stop; ++i) {
            core.run();
            if (opts.graphical_probe && i % 4 == 0) video.present();
            if (opts.graphical_probe && opts.pause_menu && i == opts.frames / 2) {
                open_pause();
                std::string reply;
                const auto expires = SDL_GetTicks() + 6000;
                while (!pause_reply(reply)) {
                    if (SDL_GetTicks() >= expires) throw std::runtime_error("pause response timed out");
                    SDL_PumpEvents();
                    SDL_Delay(8);
                }
                if (opts.turbo) audio.speed(opts.turbo);
                std::printf("n64-pause-verified\t%u\t%u\t%d\n", opts.turbo, opts.fps, int(opts.wide));
                std::fflush(stdout);
            }
        }
        if (stop || !video.frames || !dynarec)
            throw std::runtime_error("the test did not produce frames with the MIPS dynamic recompiler");
        auto state = snapshot();
        if (!opts.save.empty()) slot(12, true);
        core.run();
        if (!opts.save.empty()) slot(12, false);
        else if (!core.unserialize(state.data(), state.size()))
            throw std::runtime_error("the N64 core could not restore the test save state");
        if (!opts.picture.empty()) {
            if (!video.write_frame(opts.picture, opts.wide)) fs::remove(opts.picture);
        }
        std::printf("n64-verified\t%llu\t%zu\t%llu\n",
            static_cast<unsigned long long>(video.frames), state.size(),
            static_cast<unsigned long long>(audio.frames_out));
        return 0;
    }

    void open_pause() {
        audio.clear();
        SDL_SetWindowTitle(video.window, opts.pause_menu ? "Pausado" : "Pausado | Esc retoma");
        if (opts.pause_menu) {
            controls.release();
            SDL_HideWindow(video.window);
            std::puts("STATUS pause");
            std::fflush(stdout);
        }
    }

    bool pause_reply(std::string& buffer) {
        HANDLE pipe = GetStdHandle(STD_INPUT_HANDLE);
        DWORD waiting = 0, count = 0;
        char chunk[512];
        if (!PeekNamedPipe(pipe, nullptr, 0, nullptr, &waiting, nullptr)
                || (waiting && !ReadFile(pipe, chunk, std::min<DWORD>(waiting, sizeof(chunk)), &count, nullptr))) {
            stop = true;
            return true;
        }
        buffer.append(chunk, count);
        if (buffer.size() > sizeof(chunk)) throw std::runtime_error("invalid pause response");
        auto end = buffer.find('\n');
        if (end == std::string::npos) return false;
        if (end && buffer[end - 1] == '\r') --end;
        auto values = split(buffer.substr(0, end), '\t');
        buffer.clear();
        if (values.size() == 11 && values[0] == "apply") {
            opts.controller = values[1];
            opts.western = values[2] == "western";
            opts.linear = values[3] == "linear";
            opts.wide = values[4] == "wide";
            opts.keys = values[5];
            opts.pad = values[6];
            opts.turbo_key = values[7];
            opts.turbo = number(std::string_view(values[8]), 4);
            opts.fps = number(std::string_view(values[9]), 144);
            opts.vsync = values[10] == "on";
            controls.configure(opts.keys, opts.pad, opts.controller, opts.western);
            video.configure(opts.vsync, opts.linear, opts.wide);
        } else if (values[0] == "quit") {
            stop = true;
        }
        return true;
    }

    void play() {
        auto turbo_key = scan_code(opts.turbo_key);
        if (turbo_key == SDL_SCANCODE_UNKNOWN) throw std::runtime_error("unsupported fast-forward key");
        uint64_t last_save = SDL_GetTicks(), feedback = 0;
        bool paused = false, focused = true;
        double deadline = 0, next_draw = 0;
        unsigned last_speed = 1;
        std::string pause_input;
        auto seconds = [] { return double(SDL_GetTicksNS()) / 1e9; };
        while (!stop) {
            SDL_Event event;
            while (SDL_PollEvent(&event)) {
                if (event.type == SDL_EVENT_QUIT || event.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED) {
                    stop = true;
                } else if (event.type == SDL_EVENT_WINDOW_FOCUS_LOST) {
                    focused = false;
                } else if (event.type == SDL_EVENT_WINDOW_FOCUS_GAINED) {
                    focused = true;
                } else if (event.type == SDL_EVENT_GAMEPAD_BUTTON_DOWN && event.gbutton.button == SDL_GAMEPAD_BUTTON_GUIDE
                        && !paused && focused && controls.uses(event.gbutton.which)) {
                    paused = true;
                    open_pause();
                } else if (event.type == SDL_EVENT_KEY_DOWN && !event.key.repeat) {
                    auto key = event.key.scancode;
                    if (key == SDL_SCANCODE_ESCAPE) {
                        if (!paused) { paused = true; open_pause(); }
                        else if (!opts.pause_menu) { paused = false; SDL_SetWindowTitle(video.window, opts.title.c_str()); }
                    } else if (key == SDL_SCANCODE_RETURN && (event.key.mod & SDL_KMOD_ALT)) {
                        video.full_screen();
                    } else if (key >= SDL_SCANCODE_F1 && key <= SDL_SCANCODE_F12 && !opts.save.empty()) {
                        unsigned index = 1 + key - SDL_SCANCODE_F1;
                        bool save = (event.key.mod & SDL_KMOD_SHIFT) != 0;
                        std::string label = "F" + std::to_string(index);
                        try { slot(index, save); label += save ? " salvo" : " carregado"; }
                        catch (const std::exception& error) { label += " | "; label += error.what(); }
                        SDL_SetWindowTitle(video.window, label.c_str());
                        feedback = SDL_GetTicks() + 2300;
                    }
                }
            }
            if (stop) break;
            if (feedback && SDL_GetTicks() >= feedback) {
                SDL_SetWindowTitle(video.window, paused ? "Pausado" : opts.title.c_str());
                feedback = 0;
            }
            if (paused) {
                deadline = next_draw = 0;
                if (opts.pause_menu && pause_reply(pause_input) && !stop) {
                    turbo_key = scan_code(opts.turbo_key);
                    if (turbo_key == SDL_SCANCODE_UNKNOWN) throw std::runtime_error("unsupported fast-forward key");
                    paused = false;
                    SDL_SetWindowTitle(video.window, opts.title.c_str());
                    SDL_ShowWindow(video.window);
                    SDL_RaiseWindow(video.window);
                }
                SDL_Delay(12);
                continue;
            }
            auto speed = focused && opts.turbo && SDL_GetKeyboardState(nullptr)[turbo_key] ? opts.turbo : 1;
            double now = seconds();
            if (speed != last_speed || deadline == 0) {
                audio.speed(speed);
                deadline = now;
                last_speed = speed;
            }
            if (now < deadline) { SDL_Delay(1); continue; }
            if (audio.well_buffered()) {
                deadline = now + 0.002;
                SDL_Delay(2);
                continue;
            }
            controls.poll(focused);
            double frame = 1 / (av.timing.fps * speed);
            unsigned budget = speed * 2;
            while (!stop && now >= deadline && budget--) {
                core.run();
                deadline += frame;
            }
            if (deadline <= now) deadline = now + frame;
            double limit = opts.fps == 0 ? av.timing.fps : opts.fps;
            if (now >= next_draw) {
                video.present();
                next_draw = now + 1 / limit;
            }
            if (SDL_GetTicks() - last_save >= 5000) {
                try { flush_battery(); }
                catch (const std::exception& error) {
                    SDL_SetWindowTitle(video.window, error.what());
                    feedback = SDL_GetTicks() + 2300;
                }
                last_save = SDL_GetTicks();
            }
        }
    }
};
}

int wmain(int argc, wchar_t** argv) {
    try {
        if (argc == 2 && std::wstring_view(argv[1]) == L"--holo-api") {
            std::puts("holo-n64 1");
            return 0;
        }
        if (argc < 2) throw std::runtime_error("specify play or probe");
        std::wstring_view mode = argv[1];
        if (mode == L"--holo-gamepads" || mode == L"--holo-capture-gamepad") {
            SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, "1");
            Sdl sdl(SDL_INIT_GAMEPAD);
            if (mode == L"--holo-gamepads") print_gamepads();
            else if (argc == 3) capture_pad(utf8(argv[2]));
            return 0;
        }
        if (mode != L"play" && mode != L"probe") throw std::runtime_error("unknown N64 runtime command");
        auto config = options(argc, argv);
        bool probe = mode == L"probe";
        if (!probe && config.save.empty()) throw std::runtime_error("missing local save path");
        Sdl sdl(probe ? (config.graphical_probe ? SDL_INIT_VIDEO : 0)
                      : (SDL_INIT_VIDEO | SDL_INIT_AUDIO | SDL_INIT_GAMEPAD));
        Session session(std::move(config), probe);
        return session.run();
    } catch (const std::exception& error) {
        std::fprintf(stderr, "Nintendo 64: %s\n", error.what());
        return 1;
    }
}
