// Three.js memproyeksikan bidang 3D ke Canvas yang sama dengan teks, termasuk di worker
// tanpa WebGL. Satuan dunia mendekati satu piksel di tengah panggung (z = 0), y ke atas.
import {
  BoxGeometry, Color, ConeGeometry, CylinderGeometry, Group, IcosahedronGeometry,
  Mesh, MeshBasicMaterial, OctahedronGeometry, OrthographicCamera, PerspectiveCamera,
  Scene, TorusGeometry, Vector3,
} from 'three';
import { Projector } from 'three/addons/renderers/Projector.js';

const { sin, cos, PI } = Math;
const kubus = new BoxGeometry(), kerucut = new ConeGeometry(1, 1, 7);
const bola = new IcosahedronGeometry(1, 1), batu = new IcosahedronGeometry(1);
const kristal = new OctahedronGeometry(), cincin = new TorusGeometry(1, .045, 5, 32);
const tabung = new CylinderGeometry(1, 1, 1, 10);
const cahaya = new Vector3(-.6, .8, .55).normalize();

export function buatPanggung(g, W, H, P, tetap) {
  const horizontal = W > H;
  const proyektor = new Projector(), kamera = new PerspectiveCamera(50, W / H, 10, 8000);
  const warna = new Color(), bahan = new Map(), tempat = new Map();
  const [A, B, C] = P.aksen, [jauh, tengah, dekat] = P.bukit;
  function benda(induk, bentuk, cat, x, y, z, lebar, tinggi = lebar, tebal = lebar) {
    if (!bahan.has(cat)) bahan.set(cat, new MeshBasicMaterial({ color: cat }));
    const ob = new Mesh(bentuk, bahan.get(cat));
    ob.position.set(x, y, z);
    ob.scale.set(lebar, tinggi, tebal);
    induk.add(ob);
    return ob;
  }

  // Hanya mesh segitiga. Warnai menurut normal bidang dan tutup celah antarsisi
  // akibat antialias Canvas. Projector mengurutkan bidang dari jauh ke dekat.
  function gambar(dunia, mata, cx = W / 2, cy = H / 2) {
    const { elements } = proyektor.projectScene(dunia, mata, false, true);
    g.save();
    g.translate(cx, cy);
    g.lineJoin = 'round';
    g.lineWidth = Math.max(1.3, W / g.canvas.width);
    for (const f of elements) {
      const a = f.v1.positionScreen, b = f.v2.positionScreen, c = f.v3.positionScreen;
      const terang = .42 + .84 * Math.max(0, f.normalModel.dot(cahaya)) + .18 * f.normalModel.y;
      g.fillStyle = g.strokeStyle = warna.copy(f.material.color).multiplyScalar(terang).getStyle();
      g.beginPath();
      g.moveTo(a.x * W / 2, -a.y * H / 2);
      g.lineTo(b.x * W / 2, -b.y * H / 2);
      g.lineTo(c.x * W / 2, -c.y * H / 2);
      g.closePath();
      g.fill(); g.stroke();
    }
    g.restore();
  }

  function bangun(latar) {
    const dunia = new Scene(), gerak = [];
    const pasang = (...args) => benda(dunia, ...args);
    const grup = (x, y, z) => {
      const ob = new Group();
      ob.position.set(x, y, z);
      dunia.add(ob);
      return ob;
    };
    // Posisi dihitung dari detik adegan, tanpa bergantung pada urutan frame yang diminta.
    if (['bukit', 'rimba', 'gurun', 'awan'].includes(latar)) {
      const pasir = latar === 'gurun';
      for (let i = 0; i < 7; i++) {
        const h = 480 + tetap(i) * 630, x = (i - 3) * 480, z = -1500 + tetap(15 + i) * 550;
        const gunung = pasang(pasir ? batu : kerucut, pasir ? '#E7A659' : jauh, x, -610 + h * .5, z, 570, pasir ? h * .55 : h, 420);
        gunung.rotation.y = i;
        gunung.renderOrder = z;
        if (!pasir) {
          const salju = pasang(kerucut, '#ECF9FF', x, -610 + h * .88, z, 143, h * .25, 106);
          salju.rotation.y = i;
          salju.renderOrder = z + .01;
        }
      }
      for (let i = 0; i < 5; i++) {
        const x = (i - 2) * 430, y = latar === 'awan' ? -250 : -570;
        const bukit = pasang(batu, latar === 'awan' ? '#FFFFFF' : pasir ? '#D87539' : tengah, x, y, -350, 530, 170 + tetap(i + 4) * 180, 260);
        bukit.rotation.y = i;
        bukit.renderOrder = -350 + i;
        if (latar === 'awan') gerak.push(t => { bukit.position.y = y + 45 * sin(t * .6 + i); });
      }
      if (latar === 'awan') {
        const balon = grup(horizontal ? -820 : -350, 160, 30);
        benda(balon, bola, C, 0, 0, 0, 105, 123);
        benda(balon, kubus, B, 0, -180, 0, 62, 48);
        for (const x of [-22, 22]) benda(balon, kubus, dekat, x, -127, 0, 5, 74);
        gerak.push(t => { balon.position.y = 175 + 70 * sin(t * .7); balon.rotation.z = .1 * sin(t); });
      } else {
        const jumlah = (latar === 'rimba' ? 20 : 8) * (horizontal ? 2 : 1);
        for (let i = 0; i < jumlah; i++) {
          const z = tetap(81 + i) * 650 - 200, x = (i % 2 ? 1 : -1) * (285 + tetap(i + 32) * (horizontal ? 1100 : 400));
          const h = (latar === 'rimba' ? 650 : 350) * (.65 + tetap(62 + i) * .65);
          const pohon = grup(x, -495, z);
          benda(pohon, tabung, pasir ? tengah : dekat, 0, h * .38, 0, 22, h * .85);
          if (pasir) {
            for (const s of [-1, 1]) {
              benda(pohon, tabung, tengah, s * 53, h * (.48 + s * .08), 0, 16, h * .27);
              benda(pohon, kubus, tengah, s * 27, h * (.36 + s * .08), 0, 54, 28, 28);
            }
          } else for (let j = 0; j < 3; j++)
            benda(pohon, kerucut, [dekat, tengah, jauh][j], 0, h * (.4 + j * .21), 0, h * (.29 - j * .05), h * .52);
          pohon.children.forEach((ob, j) => { ob.renderOrder = z + j * .01; });
          gerak.push(t => { pohon.rotation.z = .026 * sin(t * 1.7 + i); });
        }
      }
    } else if (latar === 'kota' || latar === 'sirkuit') {
      const sisi = horizontal ? 10 : 5;
      for (let i = 0; i <= sisi * 2; i++) {
        const h = 280 + tetap(i) * 650, x = (i - sisi) * 145, z = -350 + tetap(i + 21) * 460;
        const gedung = grup(x, -580, z);
        gedung.rotation.y = -.45;
        benda(gedung, kubus, i % 2 ? dekat : tengah, 0, h / 2, 0, 136, h, 126);
        benda(gedung, kubus, latar === 'kota' ? jauh : A, 0, h, 0, 145, 16, 132);
        for (let j = 1; j * 70 < h - 36; j++) {
          if (latar === 'kota') benda(gedung, kubus, tetap(i * 17 + j) > .6 ? B : jauh, 0, j * 70, 65, 95, 24, 5);
          else for (const s of [-1, 1]) benda(gedung, kubus, B, s * 80, j * 70, 0, 28, 22, 28);
        }
        // Jendela harus selalu berada di depan dinding gedungnya sendiri.
        gedung.children.forEach((ob, j) => { ob.renderOrder = z + (j && latar === 'kota' ? .01 : 0); });
        if (latar === 'sirkuit') gerak.push(t => { gedung.scale.y = .55 + .25 * sin(t * 1.8 + i); });
      }
    } else if (latar === 'laut' || latar === 'air') {
      const laut = latar === 'laut';
      const sisi = horizontal ? 8 : 4;
      for (let i = 0; i <= sisi * 2; i++) {
        const x = (i - sisi) * 180, y = -490 + tetap(i) * 125;
        const karang = pasang(batu, laut ? tengah : P.aksen[i % 3], x, y, laut ? 220 : -200, 145, laut ? 45 : 250, 120);
        karang.rotation.z = laut ? .1 * sin(i) : i;
      }
      if (laut) {
        const kapal = grup(-320, -250, 130);
        benda(kapal, batu, C, 0, 0, 0, 170, 47, 70);
        benda(kapal, tabung, dekat, 0, 124, 0, 6, 260);
        benda(kapal, kerucut, '#FFF6E6', -54, 126, 0, 85, 210, 20).rotation.z = -.39;
        benda(kapal, kerucut, B, 64, 100, 0, 65, 160, 18).rotation.z = .45;
        gerak.push(t => {
          kapal.rotation.set(.08 * cos(2 * t), -.42 + .32 * sin(t * .7), .1 * sin(2 * t));
          kapal.position.set((horizontal ? -800 : -310) + 55 * sin(t * .5), -314 + 13 * cos(t * 2), 130);
        });
      } else for (let i = 0; i < 7; i++) {
        const ikan = grup(0, 0, -700 + i * 190);
        benda(ikan, batu, P.aksen[i % 3], 0, 0, 0, 100, 49, 32);
        benda(ikan, kristal, B, -100, 0, 0, 44, 52, 12);
        benda(ikan, batu, dekat, 53, 10, 15, 9);
        gerak.push(t => {
          const lintasan = W + 920;
          ikan.position.x = (t * (95 + i * 6) + i * 525) % lintasan - lintasan / 2;
          ikan.position.y = -200 + i * 95 + 34 * sin(t * 2 + i);
          ikan.rotation.y = .3 * sin(t * 6 + i);
        });
      }
    } else if (latar === 'ruang') {
      for (let i = 0; i < 2; i++) {
        const rak = grup((i ? 1 : -1) * (horizontal ? 920 : 465), -270, -110);
        rak.rotation.y = i ? -.6 : .6;
        for (let j = 0; j < 3; j++) {
          benda(rak, kubus, dekat, 0, j * 228 - 145, 0, 410, 25, 170);
          for (let k = 0; k < 7; k++) {
            const h = 100 + 90 * tetap(i * 40 + j * 8 + k);
            benda(rak, kubus, P.aksen[(j + k) % 3], (k - 3) * 48, j * 228 - 132 + h / 2, 0, 42, h, 124);
          }
        }
      }
    } else if (latar === 'tanah') {
      for (let i = 0; i < 18; i++) {
        const ob = pasang(kristal, P.aksen[i % 3], (i % 2 ? 1 : -1) * (260 + tetap(i) * (horizontal ? 1100 : 400)), -460, tetap(i + 22) * 700 - 330, 78, 130 + 280 * tetap(i + 53));
        ob.rotation.z = sin(i) * .55;
        gerak.push(t => { ob.rotation.y = t * .4 + i; });
      }
    } else if (latar === 'angkasa') {
      const planet = grup(horizontal ? -780 : -360, 140, -260);
      const inti = benda(planet, bola, A, 0, 0, 0, 220);
      benda(planet, cincin, B, 0, 0, 0, 345).rotation.x = PI / 2;
      benda(planet, cincin, C, 0, 0, 0, 393).rotation.x = PI / 2;
      const bulan = benda(planet, batu, '#FFF6E6', 0, 0, 0, 51);
      gerak.push(t => {
        planet.rotation.set(.32 + .15 * sin(t * .6), 0, -.45);
        inti.rotation.y = t * .45;
        bulan.position.set(480 * cos(t), 0, 480 * sin(t));
      });
    } else {
      // Sel dan gagasan abstrak melayang mengitari ruang kosong untuk tokoh.
      for (let i = 0; i < 12; i++) {
        const bentuk = latar === 'sel' ? batu : [kubus, cincin, kristal][i % 3];
        const ob = pasang(bentuk, P.aksen[i % 3], 0, 0, 0, 55 + tetap(i) * 95);
        gerak.push(t => {
          const q = i * PI / 6 + t * .18;
          ob.position.set((horizontal ? 1000 : 490) * cos(q), (horizontal ? 490 : 660) * sin(q), 420 * sin(q * 2));
          ob.rotation.set(i + t * .32, t * .51, q);
        });
      }
    }
    return { dunia, gerak };
  }

  function lukis(latar, t, lari) {
    if (!tempat.has(latar)) tempat.set(latar, bangun(latar));
    const { dunia, gerak } = tempat.get(latar);
    for (const ubah of gerak) ubah(t);
    kamera.position.set(440 * sin(t * .45 + lari * .005), 220 + 80 * cos(t * .5), 2100 + 130 * cos(t * .4));
    kamera.lookAt(0, 0, 0);
    gambar(dunia, kamera);
  }

  // Proyeksi ortografis menjaga perbandingan panjang batang saat diputar.
  const grafik = new Scene(), orto = new OrthographicCamera(-W / 2, W / 2, H / 2, -H / 2, 1, 4000);
  orto.position.set(0, 400, 2000);
  orto.lookAt(0, 0, 0);
  const kolom = P.aksen.map(cat => benda(grafik, kubus, cat, 0, 0, 0, horizontal ? 224 : 185));
  function batang(t, nilai, { x = W / 2, dasar = H / 2 + 270, jarak = 320, tinggi = 660 } = {}) {
    kolom.forEach((ob, i) => {
      ob.scale.y = Math.max(10, nilai[i] * tinggi / 100);
      ob.position.set((i - 1) * jarak, ob.scale.y / 2, 0);
      ob.rotation.y = .47 + .25 * sin(t * .8);
    });
    gambar(grafik, orto, x, dasar);
  }
  return { lukis, batang };
}
