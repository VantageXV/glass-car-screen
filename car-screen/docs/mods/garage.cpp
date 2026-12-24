// The example garage in C++. A program of its own here, so that it can be tried without the game; in a mod, `tick` is
// called from the mod's own loop and the houses and doors are the game's.
//   cl /std:c++17 /EHsc garage.cpp        or        g++ -std=c++17 garage.cpp -o garage -lws2_32
#include "car_screen.h"
#include <vector>

struct House { int id; std::string name; int price; bool owned, open; double x, y; };
static std::vector<House> houses = {{1, "Ocean View", 250000, true, false, 60, 40}, {2, "Little Haiti flat", 80000, false, false, -90, 60}};
static CarScreen screen("example-garage", "Garage", "home", "#2f7d5b");

// On the map: a house that is owned lights up, and its garage has a button on the card.
static void place(const House& h) {
    screen.send("{\"op\":\"place\",\"id\":\"" + std::to_string(h.id) + "\",\"x\":" + std::to_string(h.x) + ",\"y\":" + std::to_string(h.y) + ",\"name\":" + CarScreen::quote(h.name) +
        ",\"owned\":" + (h.owned ? "true" : "false") + ",\"big\":true,\"note\":" + CarScreen::quote(h.owned ? h.open ? "Garage open" : "Garage shut" : "For sale: $" + std::to_string(h.price)) +
        ",\"buttons\":[" + (h.owned ? std::string("{\"id\":\"door\",\"name\":\"") + (h.open ? "Close" : "Open") + "\"}" : "{\"id\":\"buy\",\"name\":\"Buy\"}") + "]}");
}
// To its page, apps\Example - Garage.
static void list() {
    std::string t;
    for (const House& h : houses)
        t += (t.empty() ? "" : ",") + std::string("{\"id\":") + std::to_string(h.id) + ",\"name\":" + CarScreen::quote(h.name) + ",\"price\":" + std::to_string(h.price) + ",\"owned\":" + (h.owned ? "true" : "false") +
            ",\"open\":" + (h.open ? "true" : "false") + ",\"x\":" + std::to_string(h.x) + ",\"y\":" + std::to_string(h.y) + "}";
    screen.send("{\"op\":\"tell\",\"data\":{\"houses\":[" + t + "]}}");
}
static void press(int id) {
    for (House& h : houses)
        if (h.id == id) {
            if (h.owned) h.open = !h.open; else h.owned = true;
            place(h);
        }
    list();
}
static bool has(const std::string& s, const char* t) { return s.find(t) != std::string::npos; }

static void tick() {
    for (std::string l; screen.next(l);) {
        // Your mod surely has a JSON library; looking for words is enough for so few.
        if (has(l, "\"want\":\"houses\"")) list();
        for (const House& h : houses) {
            const std::string id = std::to_string(h.id);
            if ((has(l, "\"op\":\"pressed\"") && has(l, ("\"place\":\"" + id + "\"").c_str())) || (has(l, "\"op\":\"told\"") && has(l, "\"do\":") && has(l, ("\"id\":" + id).c_str()))) { press(h.id); break; }
        }
    }
}

int main() {
    screen.start([] { for (const House& h : houses) place(h); });
    for (;;) { tick(); std::this_thread::sleep_for(std::chrono::milliseconds(50)); }
}
