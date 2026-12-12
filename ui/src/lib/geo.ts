import { useDb } from "@/lib/db";
import { invoke } from "@tauri-apps/api/core";
import { endpoint, type Profile } from "@/types";

/** Lokasi di peta. */
export interface Place {
  city: string;
  country: string;
  countryCode?: string;
  lat: number;
  lon: number;
}
/** null = alamat privat atau tidak ditemukan. */
type Found = Place | null;

const WEEK = 7 * 24 * 3600 * 1000;
const cache = useDb<Record<string, { at: number; place: Found }>>("vanta-geo-cache", {});
/** Lokasi yang diisi sendiri per profil (nama kota), menimpa hasil GeoIP. */
export const manualPlaces = useDb<Record<string, string>>("vanta-locations", {});
const pending = new Map<string, Promise<Found>>();

/** Hasil disimpan seminggu. Gagal jaringan tidak disimpan, supaya dicoba lagi nanti. */
function lookup(key: string, find: () => Promise<Found>): Promise<Found> {
  const hit = cache.value[key];
  if (hit && Date.now() - hit.at < WEEK) return Promise.resolve(hit.place);
  if (!pending.has(key)) {
    pending.set(
      key,
      find()
        .then((place) => {
          cache.value = { ...cache.value, [key]: { at: Date.now(), place } };
          return place;
        })
        .finally(() => pending.delete(key)),
    );
  }
  return pending.get(key)!;
}

async function json(url: string, signal?: AbortSignal) {
  const res = await fetch(url, { signal });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

const geoip = (ip = "") =>
  json(`https://ipwho.is/${encodeURIComponent(ip)}?fields=success,city,country,country_code,latitude,longitude`, AbortSignal.timeout(5000)).then((r): Found =>
    r.success ? { city: r.city || r.country, country: r.country, countryCode: r.country_code, lat: r.latitude, lon: r.longitude } : null,
  );

/** Lokasi komputer ini (dari IP publiknya). */
export const selfPlace = () => lookup("self", () => geoip());

export const placeOfIp = (ip: string) => lookup(`ip:${ip}`, () => geoip(ip));

/** Lokasi nama kota yang diisi manual. */
export const namedPlace = (name: string) =>
  lookup(`name:${name.trim().toLowerCase()}`, () =>
    json(`https://geocoding-api.open-meteo.com/v1/search?count=1&name=${encodeURIComponent(name.trim())}`).then((r): Found => {
      const x = r.results?.[0];
      return x ? { city: x.name, country: x.country ?? "", lat: x.latitude, lon: x.longitude } : null;
    }),
  );

/** Host server sebuah profil; Tailscale dan NetBird tidak punya satu server. */
export function hostOf(p: Profile) {
  if (p.kind === "tailscale" || p.kind === "netbird") return "";
  return endpoint(p).replace(/:\d+$/, "").replace(/^\[|\]$/g, "");
}

/** Lokasi profil: yang diisi manual, atau GeoIP dari IP publik servernya. */
export function placeOf(p: Profile): Promise<Found> {
  const name = manualPlaces.value[p.id]?.trim();
  if (name) return namedPlace(name);
  const host = hostOf(p);
  if (!host) return Promise.resolve(null);
  return lookup(`host:${host}`, async () => {
    const ip = await invoke<string | null>("resolve_host", { host });
    return ip ? geoip(ip) : null;
  });
}
