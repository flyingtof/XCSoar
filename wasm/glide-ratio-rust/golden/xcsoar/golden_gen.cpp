// SPDX-License-Identifier: GPL-2.0-or-later
//
// Native golden master generator: runs XCSoar's own C++ computers
// (GlideRatioComputer, CirclingComputer, FlyingComputer) on the scenarios
// read from stdin and writes golden lines to stdout.
//
// Built against an XCSoar checkout patched with xcsoar.patch, by
// golden/regenerate.sh. No emscripten involved.
//
// Input (golden/gen-inputs.mjs, or an existing golden.txt: extra columns
// are ignored):
//   # comment                                 (dropped)
//   @ <name> [profile=..] [average=..] [takeoff=..]
//   reset
//   lat lon alt t
// Output: the same lines, fixes followed by
//   gr averageGr circling turning turnRate flying onGround

#include "Computer/CirclingComputer.hpp"
#include "Computer/FlyingComputer.hpp"
#include "Computer/GlideRatioComputer.hpp"
#include "Computer/Settings.hpp"
#include "Geo/SimplifiedMath.hpp"
#include "NMEA/Derived.hpp"
#include "NMEA/MoreData.hpp"
#include "time/DeltaTime.hpp"
#include "time/Stamp.hpp"

#include <charconv>
#include <cmath>
#include <cstring>
#include <iostream>
#include <sstream>
#include <string>

namespace {

struct Output {
  double gr, average_gr;
  bool circling, turning;
  double turn_rate;
  bool flying, on_ground;
};

/**
 * FlyingComputer -> CirclingComputer -> GlideRatioComputer, fed like
 * XCSoar's MoreData/DerivedInfo, with the settings of the Rust API
 * (profile, average time, takeoff speed).
 */
class Pipeline {
  GlideRatioComputer computer;
  CirclingComputer circling_computer;
  FlyingComputer flying_computer;
  double takeoff_speed = 10; // m/s, XCSoar DEFAULT_TAKEOFF_SPEED
  MoreData basic;
  DerivedInfo calculated;
  ComputerSettings settings;

  /* fix -> track and ground speed, same rules as the Rust
     Engine::compute_from_fix(); distance and bearing are XCSoar's
     DistanceBearingS() */
  bool has_prev = false;
  GeoPoint prev_location;
  double prev_time = 0;
  Angle derived_track = Angle::Zero();

  /* time warp detection, as GlideComputerAirData::FlightTimes() */
  DeltaTime flight_times_delta;

public:
  Pipeline() {
    /* memset rather than MoreData::Reset() / DerivedInfo::Reset(): those
       would link most of XCSoar (task, contest, airspace...), and only
       zeroed plain fields are read here */
    std::memset(&basic, 0, sizeof(basic));
    std::memset(&calculated, 0, sizeof(calculated));
    std::memset(&settings, 0, sizeof(settings));
    settings.average_eff_time = ae60seconds;
    settings.circling.SetDefaults();
    computer.Reset();
    circling_computer.Reset();
    flying_computer.Reset();
  }

  void Reset() {
    computer.Reset();
    circling_computer.Reset();
    flying_computer.Reset();
    std::memset(&basic, 0, sizeof(basic));
    std::memset(&calculated, 0, sizeof(calculated));
    has_prev = false;
    derived_track = Angle::Zero();
    flight_times_delta.Reset();
  }

  void SetAverageTime(unsigned seconds) {
    switch (seconds) {
    case 15: settings.average_eff_time = ae15seconds; break;
    case 30: settings.average_eff_time = ae30seconds; break;
    case 90: settings.average_eff_time = ae90seconds; break;
    case 120: settings.average_eff_time = ae2minutes; break;
    case 180: settings.average_eff_time = ae3minutes; break;
    default: settings.average_eff_time = ae60seconds; break;
    }
  }

  void SetProfile(const std::string &profile) {
    if (profile == "paraglider") {
      takeoff_speed = 3;
      SetAverageTime(30);
      computer.SetMinDistance(1);
    } else if (profile == "hangglider") {
      takeoff_speed = 5;
      SetAverageTime(60);
      computer.SetMinDistance(2);
    } else {
      takeoff_speed = 10;
      SetAverageTime(60);
      computer.SetMinDistance(3);
    }
  }

  void SetTakeoffSpeed(double mps) { takeoff_speed = mps; }

  Output ComputeFromFix(double lat, double lon, double alt, double t) {
    /* invalid fix (not finite, or outside the globe): ignored, as
       Engine::compute_from_fix() does; XCSoar asserts on such values */
    if (!(std::fabs(lat) <= 90 && std::fabs(lon) <= 180 &&
          std::isfinite(alt) && std::isfinite(t)))
      return Collect();

    /* time warp (3 minutes back, or a gap above 4 hours): reset the
       flight like GlideComputerAirData::FlightTimes() */
    const TimeStamp now{FloatDuration{t}};
    if (flight_times_delta.Update(now, {}, std::chrono::minutes{3}).count() < 0) {
      Reset();
      flight_times_delta.Update(now, {}, std::chrono::minutes{3});
    }

    const GeoPoint location(Angle::Degrees(lon), Angle::Degrees(lat));
    double speed = 0;
    if (has_prev) {
      const double dt = t - prev_time;
      if (dt > 0) {
        double d;
        Angle bearing;
        DistanceBearingS(prev_location, location, &d, &bearing);
        speed = d / dt;
        if (d > 0)
          derived_track = bearing;
      }
    }
    if (!has_prev || t != prev_time) {
      has_prev = true;
      prev_location = location;
      prev_time = t;
    }
    return ComputeFull(lat, lon, alt, derived_track, speed, t);
  }

private:
  void Compute(double lat, double lon, double alt, bool flying, bool circling,
               TimeStamp now) {
    basic.location = GeoPoint(Angle::Degrees(lon), Angle::Degrees(lat));
    basic.location_available.Update(now);
    basic.gps_altitude = basic.nav_altitude = alt;
    basic.gps_altitude_available.Update(now);

    calculated.flight.flying = flying;
    calculated.circling = circling;

    VarioInfo &vario = calculated;
    computer.Compute(basic, calculated, vario, settings);
  }

  /* the track stays an Angle, as in XCSoar: converting it to degrees and
     back is lossy (RAD_TO_DEG has 12 significant digits) */
  Output ComputeFull(double lat, double lon, double alt, Angle track,
                     double ground_speed, double t) {
    const TimeStamp now{FloatDuration{t}};

    // computeFull(): FlyingComputer
    basic.time = now;
    basic.time_available.Update(now);
    basic.location = GeoPoint(Angle::Degrees(lon), Angle::Degrees(lat));
    basic.location_available.Update(now);
    basic.gps_altitude = alt;
    basic.gps_altitude_available.Update(now);
    basic.ground_speed = ground_speed;
    basic.ground_speed_available.Update(now);
    flying_computer.Compute(takeoff_speed, basic, calculated,
                            calculated.flight);

    // computeAuto(): CirclingComputer
    const bool flying = calculated.flight.flying;
    basic.time = now;
    basic.time_available.Update(now);
    basic.track = track;
    basic.track_available.Update(now);
    calculated.flight.flying = flying;
    circling_computer.TurnRate(calculated, basic, calculated.flight);
    circling_computer.Turning(calculated, basic, calculated.flight,
                              settings.circling);

    // compute(): GlideRatioComputer
    Compute(lat, lon, alt, flying, calculated.circling, now);

    return Collect();
  }

  Output Collect() const {
    const VarioInfo &vario = calculated;
    return {vario.gr,
            vario.average_gr,
            calculated.circling,
            calculated.turning,
            calculated.turn_rate_smoothed.Degrees(),
            calculated.flight.flying,
            calculated.flight.on_ground};
  }
};

/** Shortest text that parses back to the same double. */
std::string Num(double x) {
  if (std::isnan(x))
    return "NaN";
  char buf[64];
  auto r = std::to_chars(buf, buf + sizeof(buf), x);
  return {buf, r.ptr};
}

/** Output value rounded to 1e-9 (the Rust test tolerance is 1e-6). */
std::string Out(double x) {
  return std::isfinite(x) ? Num(std::round(x * 1e9) / 1e9 + 0.0) : Num(x);
}

const char *Bit(bool b) { return b ? "1" : "0"; }

} // namespace

int main() {
  std::ios::sync_with_stdio(false);
  Pipeline *p = nullptr;
  std::string line;
  while (std::getline(std::cin, line)) {
    if (line.empty() || line[0] == '#')
      continue;

    if (line.rfind("@ ", 0) == 0) {
      delete p;
      p = new Pipeline();
      // Settings in a fixed order: profile, then average, then takeoff.
      std::string profile, average, takeoff, word;
      std::istringstream words(line.substr(2));
      words >> word; // name
      while (words >> word) {
        const auto eq = word.find('=');
        const auto key = word.substr(0, eq), value = word.substr(eq + 1);
        if (key == "profile") profile = value;
        else if (key == "average") average = value;
        else if (key == "takeoff") takeoff = value;
        else {
          std::cerr << "unknown setting: " << line << '\n';
          return 1;
        }
      }
      if (!profile.empty()) p->SetProfile(profile);
      if (!average.empty()) p->SetAverageTime(std::stoul(average));
      if (!takeoff.empty()) p->SetTakeoffSpeed(std::stod(takeoff));
      std::cout << line << '\n';
      continue;
    }

    if (p == nullptr) {
      std::cerr << "line before any scenario: " << line << '\n';
      return 1;
    }

    if (line == "reset") {
      p->Reset();
      std::cout << "reset\n";
      continue;
    }

    std::istringstream fields(line);
    std::string lat, lon, alt, t;
    if (!(fields >> lat >> lon >> alt >> t)) {
      std::cerr << "bad fix: " << line << '\n';
      return 1;
    }
    const Output o = p->ComputeFromFix(std::stod(lat), std::stod(lon),
                                       std::stod(alt), std::stod(t));
    std::cout << lat << ' ' << lon << ' ' << alt << ' ' << t << ' '
              << Out(o.gr) << ' ' << Out(o.average_gr) << ' '
              << Bit(o.circling) << ' ' << Bit(o.turning) << ' '
              << Out(o.turn_rate) << ' ' << Bit(o.flying) << ' '
              << Bit(o.on_ground) << '\n';
  }
  delete p;
  return 0;
}
