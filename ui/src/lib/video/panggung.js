// Panggung gaya Three.js: WebGL sungguhan dengan cahaya, bayangan, dan kabut. Berjalan di halaman,
// karena worker WebKitGTK tidak punya WebGL. Semua gerak dihitung dari `t`, jadi pratinjau dan ekspor sama.
import {
  BufferAttribute, BufferGeometry, CanvasTexture, CapsuleGeometry, CatmullRomCurve3, Color, ConeGeometry, CylinderGeometry, DirectionalLight,
  Euler, ExtrudeGeometry, Fog, Group, HemisphereLight, IcosahedronGeometry, InstancedMesh, LatheGeometry, MathUtils, Matrix4, Mesh, MeshBasicMaterial, NeutralToneMapping,
  MeshPhysicalMaterial, MeshStandardMaterial, OrthographicCamera, PCFShadowMap, PerspectiveCamera, PlaneGeometry, PMREMGenerator, QuadraticBezierCurve3, Quaternion, Scene,
  SphereGeometry, SRGBColorSpace, TorusGeometry, TubeGeometry, Vector2, Vector3, WebGLRenderer, Box3,
} from 'three';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { SVGLoader } from 'three/addons/loaders/SVGLoader.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { bacaModel } from './model.js';
import { panggungBawaan } from './bawaan.js';
import { TEMA, acakDari } from './skema.js';

const { sin, cos, PI, min, max } = Math;
const halus = x => { const k = min(1, max(0, x)); return k * k * (3 - 2 * k); };
const acak = n => acakDari('model' + n) / 4294967296;
const LANTAI = 3.05, JARAK = 16;   // titik pandang yang menaruh y=0 di garis kaki pemain (1430 dari 1920)

/** Bukit bergelombang; bagian depan tengah rata untuk pemain. */
function tinggiMedan(x, z, tinggi, benih) {
  const g = sin(x * .11 + benih) * cos(z * .13 + benih * 2) * .5 + sin(x * .27 + z * .19 + benih * 3) * .28 + sin(x * .06 - z * .08 + benih) * .5 + .35;
  return g * tinggi * max(halus((Math.abs(x) - 5) / 12) * .55, halus((-z - 5) / 22));
}

/** Bentuk sebuah bagian dalam ukurannya sendiri, sebelum posisi dan putaran. */
function bentuk(b, benih) {
  const [l, t, d] = b.u;
  switch (b.b) {
    case 'kotak': return new RoundedBoxGeometry(l, t, d, 2, min(l, t, d) * .14);
    case 'bola': return new SphereGeometry(.5, 26, 18).scale(l, t, d);
    case 'tabung': return new CylinderGeometry(l / 2 * (b.atas ?? 1), l / 2, t, 26).scale(1, 1, d / l);
    case 'kerucut': return new ConeGeometry(l / 2, t, 26).scale(1, 1, d / l);
    case 'kapsul': return new CapsuleGeometry(min(l, t) / 2, max(.001, t - l), 6, 20).scale(max(1, l / t), 1, d / l);
    case 'cincin': return new TorusGeometry(l / 2, (b.tebal ?? l * .12) / 2, 12, 40);
    case 'batu': {
      const g = new IcosahedronGeometry(.5, 1), p = g.attributes.position;
      // Titik yang sama di segitiga bersebelahan harus bergeser sama supaya tidak robek.
      for (let i = 0; i < p.count; i++) { const k = .82 + .36 * acak(`${benih}:${p.getX(i).toFixed(2)},${p.getY(i).toFixed(2)},${p.getZ(i).toFixed(2)}`); p.setXYZ(i, p.getX(i) * k * l, p.getY(i) * k * t, p.getZ(i) * k * d); }
      g.computeVertexNormals(); return g;
    }
    case 'awan': return mergeGeometries([[0, 0, 0, .62], [-.3, -.06, .04, .42], [.3, -.05, 0, .46], [-.13, .16, -.04, .44], [.15, .15, .06, .4], [0, -.04, .2, .42]].map(([x, y, z, r]) => new SphereGeometry(r / 2, 18, 12).translate(x, y, z))).scale(l * 1.05, t * 1.5, d * 1.5);
    case 'putar': return new LatheGeometry(b.t.map(([x, y]) => new Vector2(Math.abs(x), y)), 36);
    case 'pipa': {
      // Tiga titik, seperti mulut, menjadi satu lengkung; kurva Catmull-Rom membuatnya lancip.
      const titik = b.t.map(([x, y, z = 0]) => new Vector3(x, y, z)), [p, q, s] = titik, r = (b.tebal ?? .15) / 2;
      const kurva = titik.length === 3 ? new QuadraticBezierCurve3(p, q.clone().multiplyScalar(2).sub(p.clone().add(s).multiplyScalar(.5)), s) : new CatmullRomCurve3(titik);
      return mergeGeometries([new TubeGeometry(kurva, min(60, b.t.length * 8), r, 10), ...[0, 1].map(k => { const p = kurva.getPoint(k); return new SphereGeometry(r, 10, 8).translate(p.x, p.y, p.z); })]);
    }
    case 'pelat': {
      const tebal = b.tebal ?? .15, svg = new SVGLoader().parse(`<svg xmlns="http://www.w3.org/2000/svg"><path d="${b.d}"/></svg>`);
      const g = new ExtrudeGeometry(svg.paths.flatMap(p => p.toShapes()), { depth: tebal * .6, bevelEnabled: true, bevelThickness: tebal * .2, bevelSize: tebal * .2, bevelSegments: 2, curveSegments: 8 });
      return g.translate(0, 0, -tebal * .3);
    }
    case 'medan': {
      const g = new PlaneGeometry(l, d, 70, 46).rotateX(-PI / 2), p = g.attributes.position;
      for (let i = 0; i < p.count; i++) p.setY(i, tinggiMedan(p.getX(i) + b.p[0], p.getZ(i) + b.p[2], t, benih));
      g.computeVertexNormals(); return g;
    }
    case 'air': return new PlaneGeometry(l, d, 64, 44).rotateX(-PI / 2);
  }
}

const BAHAN = {
  doff: () => new MeshStandardMaterial({ vertexColors: true, roughness: .82 }),
  kilap: () => new MeshPhysicalMaterial({ vertexColors: true, roughness: .3, clearcoat: .7, clearcoatRoughness: .2 }),
  logam: () => new MeshStandardMaterial({ vertexColors: true, roughness: .32, metalness: .85 }),
  kaca: () => new MeshPhysicalMaterial({ vertexColors: true, roughness: .06, clearcoat: 1, transparent: true, opacity: .42, depthWrite: false }),
  pijar: () => new MeshBasicMaterial({ vertexColors: true, toneMapped: false }),
  air: () => new MeshPhysicalMaterial({ vertexColors: true, roughness: .4, clearcoat: .35, envMapIntensity: .5, transparent: true, opacity: .94 }),
};

const TUMBUH = {
  goyang: (m, t, f) => m.rotation.z += .05 * sin(t * 1.6 + f) + .02 * sin(t * 3.7 + f),
  ayun: (m, t, f) => m.rotation.z += .32 * sin(t * 2 + f),
  putar: (m, t, f) => m.rotation.y += t * .9 + f,
  apung: (m, t, f) => m.position.y += .28 * sin(t * 1.3 + f),
  denyut: (m, t, f) => m.scale.multiplyScalar(1 + .07 * sin(t * 3 + f)),
  lintas: (m, t, f) => m.position.x += (t - 4) * (.6 + .3 * sin(f)),
};

/** Panggung untuk satu kanvas WebGL; `null` bila WebGL tidak ada. Wajib `tutup` bila tidak dipakai lagi. */
export function buatPanggung() {
  let mesin;
  const kanvas = document.createElement('canvas');
  try { mesin = new WebGLRenderer({ canvas: kanvas, alpha: true, antialias: true }); } catch { return null; }
  mesin.toneMapping = NeutralToneMapping;
  mesin.shadowMap.enabled = true;
  mesin.shadowMap.type = PCFShadowMap;
  mesin.setClearColor(0, 0);

  const dunia = new Scene(), surya = new DirectionalLight('#fff', 3), tepi = new DirectionalLight('#fff', .9), udara = new HemisphereLight('#fff', '#777', 1);
  surya.castShadow = true;
  surya.shadow.mapSize.set(2048, 2048);
  surya.shadow.radius = 4;
  tepi.position.set(5, 5, -9);
  dunia.add(surya, surya.target, tepi, udara);
  const pmrem = new PMREMGenerator(mesin);
  dunia.environment = pmrem.fromScene(new RoomEnvironment(), .04).texture;
  pmrem.dispose();
  const bahan = Object.fromEntries(Object.entries(BAHAN).map(([k, f]) => [k, f()]));
  const kabut = new Fog('#fff', 18, 60), jadi = new Map();
  const lensa = new PerspectiveCamera(42.5, 1, .5, 220), dekat = new PerspectiveCamera(24, 1, .2, 20), tegak = new OrthographicCamera();
  let W = 1080, H = 1920, LW = 1080, atas = 0, mutu = 1, naskah, gambar, P;

  // ---------- Teks model menjadi benda ----------
  const warnai = (asal, w) => {
    if (!asal.attributes.normal) asal.computeVertexNormals();
    // Hanya geometri dengan atribut yang sama yang bisa digabung.
    const g = asal.index ? asal.toNonIndexed() : asal, o = new BufferGeometry(), c = new Color(w), a = new Float32Array(g.attributes.position.count * 3);
    for (let i = 0; i < a.length; i += 3) { a[i] = c.r; a[i + 1] = c.g; a[i + 2] = c.b; }
    o.setAttribute('position', g.attributes.position); o.setAttribute('normal', g.attributes.normal); o.setAttribute('color', new BufferAttribute(a, 3));
    return o;
  };
  const letak = b => new Matrix4().compose(new Vector3(...b.p), new Quaternion().setFromEuler(new Euler(...b.r.map(MathUtils.degToRad))), new Vector3(...(b.b === 'grup' ? b.u : [1, 1, 1])));
  const mata = u => [-.58, .58].flatMap(s => [[s, 0, 0, 1, '#ffffff'], [s * .96, 0, .24, .62, '#141c33'], [s * .96 - .1, .14, .5, .17, '#ffffff']].map(([x, y, z, r, w]) => warnai(new SphereGeometry(r * u / 2, 18, 14).translate(x * u, y * u, z * u), w)));

  /** Gabungkan bagian yang diam menurut bahannya; yang bergerak dan tersebar menjadi simpul sendiri. */
  function rakit(daftar, benih, gerak) {
    const akar = new Group(), kumpul = {};
    const taruh = (jenis, g, m) => (kumpul[jenis] ??= []).push(g.applyMatrix4(m));
    function telusur(bagian, induk, jalur, beku) {
      bagian.forEach((b, i) => {
        const nama = `${jalur}.${i}`, m = induk.clone().multiply(letak(b));
        if (!beku && (b.g || b.sebar)) { akar.add(simpul(b, nama, induk)); return; }
        if (b.b === 'grup') return telusur(b.anak, m, nama, beku);
        if (b.b === 'mata' && !beku) { akar.add(kedip(b, m)); return; }
        if (b.b === 'air' && !beku) { akar.add(riak(b, m)); return; }
        try {
          if (b.b === 'mata') for (const g of mata(b.u[0])) taruh('kilap', g, m);
          else taruh(b.b === 'air' ? 'air' : b.m, warnai(bentuk(b, acak(benih + nama) * 9), b.w), m);
        } catch { /* bentuk yang tidak bisa dibuat dilewati */ }
      });
    }
    function simpul(b, nama, induk) {
      const { g, sebar, ...inti } = b, n = sebar?.n ?? 1, asal = { p: b.p, r: b.r };
      // Isi simpul dirakit di titik nol, lalu simpulnya yang dipindahkan dan digerakkan.
      const isi = rakit([{ ...inti, p: [0, 0, 0], r: [0, 0, 0] }], benih + nama, sebar ? null : gerak), boneka = new Group(), wadah = new Group();
      wadah.applyMatrix4(induk);
      const pose = (k, t) => {
        const f = acak(benih + nama + k) * PI * 2, a = s => acak(benih + nama + s + k);
        boneka.position.set(...asal.p); boneka.rotation.set(...asal.r.map(MathUtils.degToRad)); boneka.scale.setScalar(1);
        if (sebar) {
          boneka.position.set(sebar.x[0] + (k + a('x')) / n * (sebar.x[1] - sebar.x[0]), asal.p[1], sebar.z[0] + a('z') * (sebar.z[1] - sebar.z[0]));
          boneka.rotation.y += a('y') * PI * 2; boneka.scale.setScalar(sebar.s[0] + a('s') * (sebar.s[1] - sebar.s[0]));
        }
        if (g) TUMBUH[g](boneka, t, sebar ? f : acak(benih + nama) * 2);
        boneka.updateMatrix();
        return boneka.matrix;
      };
      if (!sebar) { wadah.add(isi); isi.matrixAutoUpdate = false; gerak?.push(t => { isi.matrix.copy(pose(0, t)); isi.matrixWorldNeedsUpdate = true; }); isi.matrix.copy(pose(0, 0)); return wadah; }
      const salinan = isi.children.filter(o => o.isMesh).map(o => { const s = new InstancedMesh(o.geometry, o.material, n); s.castShadow = o.castShadow; s.receiveShadow = o.receiveShadow; s.frustumCulled = false; wadah.add(s); return s; });
      const atur = t => { for (let k = 0; k < n; k++) { const m = pose(k, t); for (const s of salinan) s.setMatrixAt(k, m); } for (const s of salinan) s.instanceMatrix.needsUpdate = true; };
      atur(0); if (g) gerak?.push(atur);
      return wadah;
    }
    function kedip(b, m) {
      const o = new Group(), isi = jala('kilap', mergeGeometries(mata(b.u[0]))), f = acak(benih + 'mata') * 2;
      o.add(isi); o.applyMatrix4(m); gerak?.push(t => { isi.scale.y = (t + f) % 3.3 > 3.15 ? .12 : 1; });
      return o;
    }
    function riak(b, m) {
      const g = bentuk(b), p = g.attributes.position, w = new Color(b.w), c = new Float32Array(p.count * 3), o = jala('air', g), h = min(b.u[1], 3) * .5;
      for (let i = 0; i < p.count; i++) c.set([w.r, w.g, w.b], i * 3);
      g.setAttribute('color', new BufferAttribute(c, 3)); o.applyMatrix4(m);
      // Cahaya hangat di air biru menjadi abu-abu, jadi airnya sedikit menyala dengan warnanya sendiri.
      o.material = o.material.clone(); o.material.emissive.copy(w); o.material.emissiveIntensity = .45; o.material.userData.sendiri = true;
      const n = g.attributes.normal;
      // Kemiringan dihitung langsung dari rumus ombak; lebih ringan daripada menghitung ulang normal.
      const atur = t => {
        for (let i = 0; i < p.count; i++) {
          const x = p.getX(i), z = p.getZ(i), a = x * .7 + t * 1.1, k = z * .9 + t * .8 + x * .3;
          p.setY(i, h * (.5 * sin(a) + .5 * sin(k)));
          const dx = h * (.35 * cos(a) + .15 * cos(k)), dz = h * .45 * cos(k), q = 1 / Math.sqrt(dx * dx + dz * dz + 1);
          n.setXYZ(i, -dx * q, q, -dz * q);
        }
        p.needsUpdate = n.needsUpdate = true;
      };
      atur(0); gerak?.push(atur);
      return o;
    }
    telusur(daftar, new Matrix4(), '', !gerak);
    for (const [jenis, daftarnya] of Object.entries(kumpul)) akar.add(jala(jenis, mergeGeometries(daftarnya)));
    return akar;
  }
  function jala(jenis, g) {
    const o = new Mesh(g, bahan[jenis]);
    o.castShadow = !['pijar', 'kaca', 'air'].includes(jenis); o.receiveShadow = jenis !== 'pijar';
    return o;
  }
  const buang = o => { o.akar.traverse(x => { x.geometry?.dispose(); if (x.material?.userData.sendiri) x.material.dispose(); if (x.isInstancedMesh) x.dispose(); }); o.latar?.dispose(); };

  /** Langit bergradien; warna terakhir jatuh di cakrawala. */
  function langit(warna) {
    const c = document.createElement('canvas'); c.width = 4; c.height = 512;
    const q = c.getContext('2d'), tinggi = H / (W / LW), garis = min(1, max(.1, (930 - atas) / tinggi)), l = q.createLinearGradient(0, 0, 0, 512);
    warna.forEach((w, i) => l.addColorStop(i / (warna.length - 1) * garis, w));
    q.fillStyle = l; q.fillRect(0, 0, 4, 512);
    const t = new CanvasTexture(c); t.colorSpace = SRGBColorSpace;
    return t;
  }
  function ambil(teks, latar) {
    const kunci = `${latar ? `${W}:` : ''}${teks}`;
    let o = jadi.get(kunci);
    if (!o) {
      const m = bacaModel(teks), gerak = [], benih = String(acakDari(teks));
      o = { ...m, gerak, akar: rakit(m.bagian, benih, gerak) };
      if (latar) o.latar = langit(m.langit ?? P.udara);
      else {
        // Semua benda dibuat setinggi satu ruang gambar dan berdiri di dasar yang sama dengan emoji.
        const kotak = new Box3().setFromObject(o.akar), u = kotak.getSize(new Vector3()), c = kotak.getCenter(new Vector3());
        const s = .86 / max(.01, u.y, .9 * Math.hypot(u.x, u.z)), dalam = o.akar;
        dalam.position.set(-c.x, -kotak.min.y, -c.z);
        o.akar = new Group(); o.akar.add(dalam); o.akar.scale.setScalar(s); o.akar.position.y = -.44;
      }
      jadi.set(kunci, o);
    }
    o.dipakai = true;
    return o;
  }

  // ---------- Melukis ----------
  const teksLatar = n => gambar.latar[n] || panggungBawaan(naskah, n, P);
  function terangi(n, untuk) {
    const o = ambil(teksLatar(n), true), l = o.langit ?? P.udara, c = o.cahaya ?? { warna: '#fff4e0', arah: [-6, 10, 8], kuat: 3 };
    const w = new Color(l[Math.floor((l.length - 1) / 2)]), terang = .3 * w.r + .59 * w.g + .11 * w.b;
    surya.color.set(c.warna); surya.intensity = c.kuat;
    udara.color.set(l[0]).lerp(new Color('#ffffff'), .45); udara.groundColor.set(l.at(-1)).multiplyScalar(.55); udara.intensity = .7 + terang * .9;
    tepi.color.set(l.at(-1)).lerp(new Color('#ffffff'), .3);
    dunia.environmentIntensity = .28 + terang * .35;
    const arah = new Vector3(...c.arah); if (arah.y < 1.5) arah.y = 1.5; arah.normalize();
    const luas = untuk === 'latar' ? 17 : .9, pusat = untuk === 'latar' ? [0, 0, -7] : [0, 0, 0], jauh = luas * 3;
    surya.target.position.set(...pusat); surya.position.copy(arah).multiplyScalar(jauh).add(surya.target.position);
    const k = surya.shadow.camera;
    k.left = k.bottom = -luas; k.right = k.top = luas; k.near = .1; k.far = jauh * 2; k.updateProjectionMatrix();
    surya.shadow.normalBias = luas * .003; surya.shadow.bias = -.0004;
    return o;
  }
  function potret(o, kamera, w, h) {
    dunia.add(o.akar);
    mesin.setViewport(0, 0, w, h); mesin.setScissor(0, 0, w, h); mesin.setScissorTest(true);
    mesin.render(dunia, kamera);
    dunia.remove(o.akar);
    dunia.background = dunia.fog = null;
  }
  // Satu piksel tepi dibuang: di luar petak masih ada sisa gambar sebelumnya, yang ikut terbaca saat dihaluskan.
  const tempel = (g, w, h, x, y, lebar, tinggi, tepi = 0) => g.drawImage(kanvas, tepi, kanvas.height - h + tepi, w - tepi * 2, h - tepi * 2, x, y, lebar, tinggi);

  /** Pemandangan adegan `n` selayar penuh. `lari` = kamera ikut berjalan bersama pemain. */
  function latar(g, { n, t, d }, lari) {
    const o = terangi(n, 'latar'), k = min(1, max(0, t / d)), w = Math.round(W * mutu), h = Math.round(H * mutu), x = (1 - 2 * k) * (lari ? 3.4 : 1.5);
    for (const f of o.gerak) f(t);
    lensa.position.set(x, 3.4 + .12 * sin(t * .5), JARAK);
    lensa.lookAt(lari ? x : x * .12, LANTAI, 0);
    lensa.aspect = LW / 1920; lensa.setViewOffset(LW, 1920, 0, atas, LW, H * LW / W);
    dunia.background = o.latar;
    if (o.kabut) { kabut.color.set(o.kabut.warna); kabut.near = o.kabut.dari; kabut.far = o.kabut.sampai; dunia.fog = kabut; }
    potret(o, lensa, w, h);
    tempel(g, w, h, 0, 0, W, H);
  }
  const punya = e => !!gambar.benda[e];
  /** Tokoh atau benda di kotak `u`×`u`, seperti emoji yang digantikannya; berputar pelan supaya bentuknya terasa. */
  function benda(g, e, { n, t }, x, y, u) {
    terangi(n, 'benda');
    const o = ambil(gambar.benda[e], false), s = Math.ceil(min(W, H, max(48, u * 1.3 * (W / LW))) * mutu);
    for (const f of o.gerak) f(t);
    o.akar.rotation.y = .3 + .3 * sin(t * .8);
    dekat.position.set(0, .3, 2.33); dekat.lookAt(0, 0, 0);
    potret(o, dekat, s, s);
    tempel(g, s, s, x, y, u, u, 2);
  }
  let grafik;
  /** Grafik batang tiga dimensi; `x` dan `dasar` = titik tengah alasnya di layar. */
  function batang(g, n, t, nilai, { x, dasar, jarak, tinggi }) {
    terangi(n, 'benda');
    grafik ??= { akar: new Group(), kolom: [0, 1, 2].map(() => new Mesh(new RoundedBoxGeometry(1, 1, 1, 3, .05), new MeshPhysicalMaterial({ roughness: .35, clearcoat: .6 }))) };
    grafik.kolom.forEach((o, i) => {
      const h = max(10, nilai[i] * tinggi / 100);
      o.material.color.set(P.aksen[i]); o.scale.set(W > H ? 224 : 185, h, W > H ? 224 : 185); o.position.set((i - 1) * jarak, h / 2, 0); o.rotation.y = .47 + .25 * sin(t * .8); grafik.akar.add(o);
    });
    Object.assign(tegak, { left: -W / 2, right: W / 2, top: H / 2, bottom: -H / 2, near: 1, far: 5000 }); tegak.updateProjectionMatrix();
    tegak.position.set(0, 400, 2000); tegak.lookAt(0, 0, 0);
    const w = Math.round(W * mutu), h = Math.round(H * mutu);
    potret(grafik, tegak, w, h);
    tempel(g, w, h, x - W / 2, dasar - H / 2, W, H);
  }

  return {
    latar, benda, punya, batang,
    /** Naskah dan model yang dilukis berikutnya; model yang tidak dipakai lagi dibuang. */
    pasang(naskahnya, gambarnya, horizontal, mutunya = .6) {
      naskah = naskahnya; gambar = gambarnya; P = TEMA[naskah.gaya.tema] || TEMA.langit; mutu = mutunya;
      [W, H, LW, atas] = horizontal ? [1920, 1080, 2400, 410] : [1080, 1920, 1080, 0];
      const w = Math.round(W * mutu), h = Math.round(H * mutu);
      if (kanvas.width !== w || kanvas.height !== h) mesin.setSize(w, h, false);
      const perlu = new Set([...Object.values(gambar.benda), ...naskah.adegan.map((_, n) => `${W}:${teksLatar(n)}`)]);
      for (const [k, o] of jadi) if (!perlu.has(k)) { buang(o); jadi.delete(k); }
    },
    tutup() { for (const o of jadi.values()) buang(o); jadi.clear(); mesin.dispose(); mesin.forceContextLoss(); },
  };
}
