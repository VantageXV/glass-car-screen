// car_screen.h: links a mod to the car screen. One file, C++17, nothing else needed. Free to use, change and ship.
//
//   static CarScreen screen("my-garage", "My garage", "home", "#2f7d5b");
//   screen.start([] { screen.send(R"({"op":"place","id":"h1","x":60,"y":40,"name":"Beach house","owned":true})"); });
//   ... in the mod's own tick:
//   for (std::string line; screen.next(line);) { /* what the car screen says, one JSON object each */ }
//
// It works on a thread of its own and never makes the game wait. Without a car screen nothing happens, and it keeps
// looking for one. `told` is called each time a link is made: send everything there, since a new link starts empty.
#pragma once
#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstdio>
#include <deque>
#include <functional>
#include <mutex>
#include <string>
#include <thread>
#ifdef _WIN32
#include <winsock2.h> // (before windows.h, or define WIN32_LEAN_AND_MEAN)
#include <ws2tcpip.h>
#ifdef _MSC_VER
#pragma comment(lib, "ws2_32.lib")
#endif
#else
#include <arpa/inet.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
#endif

class CarScreen {
public:
    /// The id says who it is: small letters, digits and dashes. An app in car-screen\apps with the same id is this mod's page.
    CarScreen(std::string id, std::string name, std::string icon = "plug", std::string color = "#4c9dff")
        : hello_("{\"hello\":" + quote(name) + ",\"id\":" + quote(id) + ",\"icon\":" + quote(icon) + ",\"color\":" + quote(color) + "}\n") {}
    ~CarScreen() { stop(); }

    void start(std::function<void()> told) {
        if (work_.joinable()) return;
        told_ = std::move(told);
        run_ = true;
        work_ = std::thread([this] { work(); });
    }
    /// Call it before the mod is unloaded. (Not from DllMain, which can't wait for a thread.)
    void stop() {
        run_ = false;
        if (work_.joinable()) work_.join();
    }
    bool connected() const { return on_; }
    /// One JSON object, without a line break in it. Dropped while there is no car screen.
    void send(const std::string& json) {
        if (!on_) return;
        std::lock_guard<std::mutex> l(m_);
        out_ += json + "\n";
    }
    /// The next thing that the car screen said. False if there is none.
    bool next(std::string& line) {
        std::lock_guard<std::mutex> l(m_);
        if (in_.empty()) return false;
        line = std::move(in_.front());
        in_.pop_front();
        return true;
    }
    /// A text as JSON has it, quotes included.
    static std::string quote(const std::string& s) {
        std::string o = "\"";
        for (unsigned char c : s) {
            if (c == '"' || c == '\\') o += '\\', o += char(c);
            else if (c < 32) { char b[8]; std::snprintf(b, sizeof b, "\\u%04x", c); o += b; }
            else o += char(c);
        }
        return o + "\"";
    }

private:
#ifdef _WIN32
    using Sock = SOCKET;
    static void shut(Sock s) { closesocket(s); }
    static bool waits() { const int e = WSAGetLastError(); return e == WSAETIMEDOUT || e == WSAEWOULDBLOCK; }
#else
    using Sock = int;
    static void shut(Sock s) { ::close(s); }
    static bool waits() { return errno == EAGAIN || errno == EWOULDBLOCK; }
#endif
    static bool all(Sock s, const std::string& t) {
        for (size_t i = 0; i < t.size();) {
            const auto n = ::send(s, t.data() + i, int(t.size() - i), 0);
            if (n <= 0) return false;
            i += size_t(n);
        }
        return true;
    }
    void work() {
#ifdef _WIN32
        WSADATA d;
        if (WSAStartup(MAKEWORD(2, 2), &d)) return;
#endif
        while (run_) {
            const Sock s = ::socket(AF_INET, SOCK_STREAM, 0);
            sockaddr_in a{};
            a.sin_family = AF_INET;
            a.sin_port = htons(47818);
            a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
            if (::connect(s, reinterpret_cast<sockaddr*>(&a), sizeof a) == 0 && all(s, hello_)) link(s);
            shut(s);
            for (int i = 0; i < 30 && run_; i++) std::this_thread::sleep_for(std::chrono::milliseconds(100));
        }
#ifdef _WIN32
        WSACleanup();
#endif
    }
    void link(Sock s) {
#ifdef _WIN32
        const DWORD ms = 20;
        setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, reinterpret_cast<const char*>(&ms), sizeof ms);
#else
        const timeval ms{0, 20000};
        setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &ms, sizeof ms);
#endif
        { std::lock_guard<std::mutex> l(m_); out_.clear(); in_.clear(); }
        on_ = true;
        if (told_) told_();
        std::string rest;
        for (char b[4096]; run_;) {
            std::string t;
            { std::lock_guard<std::mutex> l(m_); t.swap(out_); }
            if (!all(s, t)) break;
            const auto n = ::recv(s, b, sizeof b, 0);
            if (n == 0 || (n < 0 && !waits())) break;
            if (n < 0) continue;
            rest.append(b, size_t(n));
            std::lock_guard<std::mutex> l(m_);
            for (size_t e; (e = rest.find('\n')) != std::string::npos; rest.erase(0, e + 1))
                if (in_.size() < 1000) in_.push_back(rest.substr(0, e));
        }
        on_ = false;
    }

    std::string hello_, out_;
    std::deque<std::string> in_;
    std::function<void()> told_;
    std::mutex m_;
    std::atomic<bool> run_{false}, on_{false};
    std::thread work_;
};
