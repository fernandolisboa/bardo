// The one fixed film for the reference engine (spike #606, issue #623):
// instead of a film written in C++ per video, it reads a motion-guide JSON
// scene (`bardo.motion-guide/1`) and draws it with the engine's own shapes
// (scene.hpp). The MOTION_GUIDE_SCENE environment variable names the file,
// or is `-` for standard input, which is how Bardo sends it. Bardo writes
// the scene from a guide its checks passed (`MotionGuide` in
// crates/domain): this parser is small and trusting (no
// trailing-garbage check), and a malformed scene only stops the run.
// Evaluation mirrors crates/domain/src/motion_guide/sample.rs step for
// step, `cycle` included, so both renderers see the same triangles in the
// same order.
#include "film.hpp"
#include <cstdlib>
#include <iostream>
#include <map>
#include <memory>
#include <sstream>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

namespace json {
struct Value {
    enum Kind { Null, Bool, Number, String, Array, Object } kind = Null;
    double number = 0;
    bool boolean = false;
    std::string text;
    std::vector<Value> items;
    std::vector<std::pair<std::string, Value>> fields;
    const Value* get(const char* key) const {
        // A null counts as left out, as serde reads it on the Rust side.
        for (auto& f : fields) if (f.first == key) return f.second.kind == Null ? nullptr : &f.second;
        return nullptr;
    }
    const Value& at(const char* key) const {
        auto v = get(key);
        if (!v) throw runtime_error(string("missing ") + key);
        return *v;
    }
    double num() const { if (kind != Number) throw runtime_error("expected a number"); return number; }
};
struct Parser {
    const string& s; size_t i = 0;
    void ws() { while (i < s.size() && strchr(" \t\r\n", s[i])) i++; }
    char peek() { ws(); if (i >= s.size()) throw runtime_error("unexpected end of JSON"); return s[i]; }
    void expect(char c) { if (peek() != c) throw runtime_error(string("expected ") + c); i++; }
    // One escape after its backslash, as serde_json writes them; \u as
    // UTF-8, so names stay as distinct as Bardo's checks saw them.
    void escape(string& out) {
        const char e = s.at(i++);
        switch (e) {
        case 'n': out += '\n'; return;
        case 't': out += '\t'; return;
        case 'r': out += '\r'; return;
        case 'b': out += '\b'; return;
        case 'f': out += '\f'; return;
        case 'u': break;
        default: out += e; return;
        }
        unsigned code = unsigned(stoul(s.substr(i, 4), nullptr, 16)); i += 4;
        if (code >= 0xD800 && code < 0xDC00 && s.compare(i, 2, "\\u") == 0) {
            const unsigned low = unsigned(stoul(s.substr(i + 2, 4), nullptr, 16));
            if (low >= 0xDC00 && low < 0xE000) { code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00); i += 6; }
        }
        if (code < 0x80) out += char(code);
        else if (code < 0x800) { out += char(0xC0 | code >> 6); out += char(0x80 | (code & 0x3F)); }
        else if (code < 0x10000) { out += char(0xE0 | code >> 12); out += char(0x80 | (code >> 6 & 0x3F)); out += char(0x80 | (code & 0x3F)); }
        else { out += char(0xF0 | code >> 18); out += char(0x80 | (code >> 12 & 0x3F)); out += char(0x80 | (code >> 6 & 0x3F)); out += char(0x80 | (code & 0x3F)); }
    }
    string str() {
        expect('"'); string out;
        while (i < s.size() && s[i] != '"') {
            if (s[i] == '\\') { i++; escape(out); }
            else out += s[i++];
        }
        expect('"'); return out;
    }
    Value value() {
        Value v; char c = peek();
        if (c == '{') {
            v.kind = Value::Object; i++;
            if (peek() == '}') { i++; return v; }
            for (;;) { string k = str(); expect(':'); v.fields.emplace_back(k, value()); if (peek() == ',') { i++; continue; } expect('}'); return v; }
        }
        if (c == '[') {
            v.kind = Value::Array; i++;
            if (peek() == ']') { i++; return v; }
            for (;;) { v.items.push_back(value()); if (peek() == ',') { i++; continue; } expect(']'); return v; }
        }
        if (c == '"') { v.kind = Value::String; v.text = str(); return v; }
        if (!s.compare(i, 4, "true")) { i += 4; v.kind = Value::Bool; v.boolean = true; return v; }
        if (!s.compare(i, 5, "false")) { i += 5; v.kind = Value::Bool; return v; }
        if (!s.compare(i, 4, "null")) { i += 4; return v; }
        size_t used = 0; v.kind = Value::Number;
        v.number = stod(s.substr(i, 40), &used); i += used; return v;
    }
};
}  // namespace json

namespace {
enum Ease { LINEAR, SMOOTH, HOLD };
Ease ease(const json::Value& k) {
    auto e = k.get("ease");
    if (!e) return LINEAR;
    return e->text == "smooth" ? SMOOTH : e->text == "hold" ? HOLD : LINEAR;
}
V vec(const json::Value& a) { return {a.items.at(0).num(), a.items.at(1).num(), a.items.at(2).num()}; }
V vecOr(const json::Value& k, const char* key, V fallback) { auto v = k.get(key); return v ? vec(*v) : fallback; }
double numOr(const json::Value& k, const char* key, double fallback) { auto v = k.get(key); return v ? v->num() : fallback; }
bool boolOr(const json::Value& k, const char* key, bool fallback) { auto v = k.get(key); return v ? v->boolean : fallback; }

struct Key { int at; Ease ease; V position, rotation, size; double lens = 0, roll = 0; V target; };
struct Shape {
    int kind, group; C color; int detail; bool tapered; V top; int parent; int from, until;
    int repeat; V offset; int cycle; vector<Key> keys;
};
struct ShotData { string name; int frames; bool shadows; double fog; vector<Key> camera; };
struct World { V low{232,225,206}, high{117,133,150}, sun{.65,.83,.42}; double fog = 90; };

json::Value root;
World world;
vector<ShotData> shots;
vector<Shape> shapes;
vector<string> names;

// The two keys around `frame` and how far between them, eased.
void between(const vector<Key>& keys, int frame, int& a, int& b, double& t) {
    const int last = int(keys.size()) - 1;
    if (frame <= keys[0].at) { a = b = 0; t = 0; return; }
    if (frame >= keys[last].at) { a = b = last; t = 0; return; }
    int k = 0;
    while (keys[k + 1].at <= frame) k++;
    double u = double(frame - keys[k].at) / double(keys[k + 1].at - keys[k].at);
    a = k; b = k + 1;
    t = keys[k].ease == LINEAR ? u : keys[k].ease == SMOOTH ? u * u * (3 - 2 * u) : 0;
}
V lerp(V a, V b, double t) { return {a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t}; }
Basis turn(V deg) {
    const double r = pi / 180;
    return ry(deg.y * r) * rx(deg.x * r) * rz(deg.z * r);
}

void stage(Scene& s, Beat& t) {
    const ShotData& shot = shots.at(t.shot);
    vector<Frame> frames;
    frames.reserve(shapes.size());
    for (size_t i = 0; i < shapes.size(); i++) {
        const Shape& sh = shapes[i];
        // Past its first key, a cycle reads the keys at the frame wrapped
        // back over the cycle's length (sample.rs, key_frame).
        const int first = sh.keys[0].at;
        const int readAt = sh.cycle > 0 && t.frame > first ? first + (t.frame - first) % sh.cycle : t.frame;
        int ka, kb; double u;
        between(sh.keys, readAt, ka, kb, u);
        V pos = lerp(sh.keys[ka].position, sh.keys[kb].position, u);
        V rot = lerp(sh.keys[ka].rotation, sh.keys[kb].rotation, u);
        V size = lerp(sh.keys[ka].size, sh.keys[kb].size, u);
        Frame parent = sh.parent >= 0 ? frames[sh.parent] : Frame{};
        Basis r = turn(rot);
        frames.push_back(parent.at(pos, r));
        if ((sh.from >= 0 && t.frame < sh.from) || (sh.until >= 0 && t.frame > sh.until)) continue;
        // The clean pass keeps the empty set: ground, set and backdrop.
        if (s.empty && !(sh.group == GROUND || sh.group == SET || sh.group == BACKDROP)) continue;
        s.group = sh.group;
        for (int c = 0; c < sh.repeat; c++) {
            Frame f = parent.at(pos + sh.offset * double(c), r);
            if (sh.kind == 0) s.box(Frame{}, f.o, size, sh.color, f.b, sh.top);
            else if (sh.kind == 1) s.ball(Frame{}, f.o, size, sh.color, f.b, sh.detail);
            else s.tube(f(V{0, -size.y / 2, 0}), f(V{0, size.y / 2, 0}), size.x, size.z, sh.color, sh.detail);
        }
    }
    int ka, kb; double u;
    between(shot.camera, t.local, ka, kb, u);
    const Key& a = shot.camera[ka];
    const Key& b = shot.camera[kb];
    s.camera(lerp(a.position, b.position, u), lerp(a.target, b.target, u), mix(a.lens, b.lens, u), mix(a.roll, b.roll, u) * pi / 180);
    s.low = world.low; s.high = world.high; s.sun = world.sun;
    s.farFog = shot.fog > 0 ? shot.fog : world.fog;
    t.shadows = shot.shadows;
}

Film load() {
    const char* path = getenv("MOTION_GUIDE_SCENE");
    if (!path) { fprintf(stderr, "Set MOTION_GUIDE_SCENE to a scene file\n"); exit(2); }
    // "-" reads the scene from standard input: Bardo sends it there, so no
    // file path has to survive the conversion to the console's code page.
    std::stringstream text;
    if (!strcmp(path, "-")) {
#ifdef _WIN32
        _setmode(_fileno(stdin), _O_BINARY);
#endif
        text << std::cin.rdbuf();
    } else {
        std::ifstream in(path, std::ios::binary);
        text << in.rdbuf();
    }
    const string body = text.str();
    try {
        json::Parser p{body};
        root = p.value();
        if (auto w = root.get("world")) {
            world.low = vecOr(*w, "sky_low", world.low); world.high = vecOr(*w, "sky_high", world.high);
            world.sun = vecOr(*w, "sun", world.sun); world.fog = numOr(*w, "fog", world.fog);
        }
        for (auto& j : root.at("shots").items) {
            ShotData s{j.at("name").text, int(j.at("frames").num()), boolOr(j, "shadows", true), numOr(j, "fog", 0), {}};
            for (auto& k : j.at("camera").items)
                s.camera.push_back({int(k.at("at").num()), ease(k), vec(k.at("position")), {}, {}, k.at("lens").num(), numOr(k, "roll", 0), vec(k.at("target"))});
            shots.push_back(s);
        }
        std::map<string, int> index;
        static const std::map<string, int> groups{{"ground", GROUND}, {"set", SET}, {"prop", PROP}, {"lead", LEAD},
                                                   {"second", SECOND}, {"crowd", CROWD}, {"fx", FX}, {"backdrop", BACKDROP}};
        if (auto list = root.get("shapes")) for (auto& j : list->items) {
            Shape sh{};
            const string kind = j.at("kind").text;
            sh.kind = kind == "box" ? 0 : kind == "ball" ? 1 : 2;
            sh.group = groups.at(j.at("group").text);
            sh.color = C(stoul(j.at("color").text.substr(1), nullptr, 16)) | (boolOr(j, "unlit", false) ? 0x1000000u : 0u);
            sh.detail = int(numOr(j, "detail", sh.kind == 1 ? 10 : 8));
            sh.top = {1, 1, 1};
            if (auto tp = j.get("taper")) sh.top = {tp->items.at(0).num(), 1, tp->items.at(1).num()};
            auto parent = j.get("parent");
            sh.parent = parent ? index.at(parent->text) : -1;
            sh.from = int(numOr(j, "from", -1)); sh.until = int(numOr(j, "until", -1));
            sh.cycle = int(numOr(j, "cycle", 0));
            sh.repeat = 1;
            if (auto r = j.get("repeat")) { sh.repeat = int(r->at("count").num()); sh.offset = vec(r->at("offset")); }
            V size{};
            for (auto& k : j.at("keys").items) {
                size = vecOr(k, "size", size);
                sh.keys.push_back({int(k.at("at").num()), ease(k), vec(k.at("position")), vecOr(k, "rotation", V{}), size});
            }
            index[j.at("name").text] = int(shapes.size());
            shapes.push_back(sh);
        }
    } catch (const exception& e) {
        fprintf(stderr, "Scene %s: %s\n", path, e.what());
        exit(2);
    }
    names.reserve(shots.size());
    vector<Shot> list;
    for (auto& s : shots) { names.push_back(s.name); list.push_back({names.back().c_str(), s.frames, stage}); }
    return Film{int(numOr(root, "fps", 24)), list};
}
}  // namespace

const Film film = load();
