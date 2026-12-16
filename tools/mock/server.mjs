#!/usr/bin/env node
/**
 * Local stand-in for Navidrome. This exists only for development and UI tests.
 * Run: node tools/mock/server.mjs
 * Credentials: demo / demo-music (override MOCK_PASSWORD and MOCK_PORT).
 */
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const DIR = dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.MOCK_PORT ?? 4545);
const USER = process.env.MOCK_USER ?? 'demo';
const PASSWORD = process.env.MOCK_PASSWORD ?? 'demo-music';
const BASE = `http://127.0.0.1:${PORT}`;

const artists = [
  { id: 'ar-1', name: 'Mina Vale' },
  { id: 'ar-2', name: 'The Long Rooms' },
  { id: 'ar-3', name: 'Ivo Mar' },
  { id: 'ar-4', name: 'Lumen Field' },
  { id: 'ar-5', name: 'Ana Pera' },
  { id: 'ar-6', name: 'Sora Haze' },
];

const albumSeeds = [
  ['al-1', 'Quiet Architecture', 'ar-1', 2025, 'Dream Pop', '2025-11-21T10:00:00Z', 31, 4, [['Paper Lanterns', 201], ['Low Tide', 220], ['Rooms in Rain', 248], ['After the Last Train', 275]]],
  ['al-9', 'Fio de Luz', 'ar-5', 2025, 'MPB', '2025-10-04T10:00:00Z', 18, 3, [['Fio de Luz', 216], ['Passo', 201], ['Clareira', 234]]],
  ['al-5', 'Salt & Signal', 'ar-3', 2025, 'Electronic', '2025-09-18T10:00:00Z', 42, 5, [['Carrier', 202], ['Salt', 190], ['Signal', 231], ['Low Orbit', 218], ['Tidal Lock', 244]]],
  ['al-3', 'Northbound', 'ar-2', 2024, 'Indie Folk', '2024-11-02T10:00:00Z', 67, 5, [['Departure', 180], ['Nine Hours', 245], ['Snowline', 210], ['Northbound', 262], ['Arrival', 190]]],
  ['al-7', 'Soft Engines', 'ar-4', 2024, 'Ambient', '2024-06-14T10:00:00Z', 25, 4, [['Soft Engine', 280], ['Glass Lift', 241], ['Circulation', 310], ['Warm Data', 265]]],
  ['al-10', 'Blue Hour Radio', 'ar-6', 2022, 'Dream Pop', '2022-10-09T10:00:00Z', 54, 4, [['Blue Hour', 238], ['Radio Silence', 221], ['Aerials', 246], ['Sixteen', 204]]],
  ['al-2', 'Paper Weather', 'ar-1', 2023, 'Art Pop', '2023-05-19T10:00:00Z', 12, 3, [['Folded Maps', 198], ['Window Seat', 232], ['Forecast', 241]]],
  ['al-6', 'Cornerlight', 'ar-3', 2022, 'Downtempo', '2022-02-11T10:00:00Z', 20, 4, [['Cornerlight', 231], ['Amber', 219], ['Slow Door', 257], ['Late Sun', 244]]],
  ['al-8', 'Matinal', 'ar-5', 2023, 'MPB', '2023-08-25T10:00:00Z', 9, 4, [['Matinal', 195], ['Janela', 212], ['Rio de Prata', 226], ['Fim de Tarde', 238]]],
  ['al-4', 'A Smaller Sky', 'ar-2', 2021, 'Indie Folk', '2021-03-26T10:00:00Z', 15, 4, [['Morning Debt', 215], ['A Smaller Sky', 238], ['Weathervane', 190], ['Home in the Dark', 267]]],
];

let trackSeq = 0;
const albums = new Map();
const tracks = new Map();

for (const [id, name, artistId, year, genre, created, playCount, , songSeeds] of albumSeeds) {
  const artist = artists.find((item) => item.id === artistId);
  const songs = songSeeds.map(([title, duration], index) => {
    trackSeq += 1;
    const track = {
      id: `tr-${trackSeq}`,
      title,
      artist: artist.name,
      artistId,
      album: name,
      albumId: id,
      coverArt: id,
      duration,
      track: index + 1,
      discNumber: 1,
      year,
      genre,
      bitRate: 320,
      suffix: 'mp3',
      contentType: 'audio/mpeg',
      playCount: Math.max(0, Math.round((playCount / 3) * (1 - index * 0.12))),
      starred: false,
    };
    tracks.set(track.id, track);
    return track;
  });
  albums.set(id, {
    id,
    name,
    artist: artist.name,
    artistId,
    coverArt: id,
    year,
    songCount: songs.length,
    duration: songs.reduce((sum, song) => sum + song.duration, 0),
    genre,
    created,
    playCount,
    starred: false,
    songs,
  });
}

const albumOrder = {
  newest: albumSeeds.slice(0, 10).map(([id]) => id),
  frequent: ['al-7', 'al-1', 'al-5', 'al-3', 'al-8', 'al-6', 'al-10', 'al-2', 'al-4', 'al-9'],
  recent: ['al-5', 'al-1', 'al-9', 'al-3', 'al-2', 'al-10', 'al-8', 'al-6', 'al-7', 'al-4'],
  alphabeticalByName: [...albums.values()].sort((a, b) => a.name.localeCompare(b.name)).map((a) => a.id),
  alphabeticalByArtist: [...albums.values()].sort((a, b) => a.artist.localeCompare(b.artist) || a.name.localeCompare(b.name)).map((a) => a.id),
};

function publicAlbum(album) {
  const { songs, ...rest } = album;
  return rest;
}

function publicTrack(track) {
  return { ...track, path: `Mock/Music/${track.artist}/${track.album}/${track.title}.mp3`, size: 7123456 };
}

const playlists = [
  { id: 'pl-1', name: 'Late Light', comment: 'Slow, warm and after hours.', owner: USER, public: false, coverArt: 'al-1', changed: '2026-11-28T21:15:00Z', entry: ['tr-3', 'tr-4', 'tr-16', 'tr-7', 'tr-33', 'tr-12'] },
  { id: 'pl-2', name: 'Sunday Mornings', comment: 'Coffee, open windows, nowhere to be.', owner: USER, public: true, coverArt: 'al-8', changed: '2026-11-09T09:40:00Z', entry: ['tr-31', 'tr-32', 'tr-5', 'tr-21', 'tr-19'] },
  { id: 'pl-3', name: 'Deep Work', comment: 'Long rooms and soft engines.', owner: USER, public: false, coverArt: 'al-7', changed: '2026-10-22T14:05:00Z', entry: ['tr-25', 'tr-26', 'tr-27', 'tr-34', 'tr-36', 'tr-6', 'tr-18'] },
].map((playlist) => ({
  ...playlist,
  songCount: playlist.entry.length,
  duration: playlist.entry.reduce((sum, id) => sum + (tracks.get(id)?.duration ?? 0), 0),
}));

const artistBiographies = {
  'ar-1': '<p>Mina Vale makes slow, luminous pop songs about rooms, weather and the quiet parts of the day. Based between Lisbon and Porto, she records with a small group of friends and releases everything herself.</p>',
  'ar-2': '<p>The Long Rooms are a folk-leaning trio who write about distance, maps and the people who wait at the other end of a journey.</p>',
  'ar-3': '<p>Ivo Mar builds electronic music from field recordings, old drum machines and late-night bus rides.</p>',
  'ar-4': '<p>Lumen Field is an ambient project centred on soft synths, tape loops and patient repetition.</p>',
  'ar-5': '<p>Ana Pera writes warm MPB songs with close harmonies and a fondness for open windows.</p>',
  'ar-6': '<p>Sora Haze makes dream pop for blue hours and long motorways.</p>',
};

const similarArtistIds = {
  'ar-1': ['ar-6', 'ar-5', 'ar-4'],
  'ar-2': ['ar-5', 'ar-1'],
  'ar-3': ['ar-4', 'ar-6'],
  'ar-4': ['ar-3', 'ar-1'],
  'ar-5': ['ar-1', 'ar-2'],
  'ar-6': ['ar-1', 'ar-3'],
};

function artistShort(artist) {
  return {
    ...artist,
    albumCount: [...albums.values()].filter((album) => album.artistId === artist.id).length,
    starred: false,
  };
}

function sendJson(res, body, status = 200) {
  const payload = JSON.stringify(body);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Length': Buffer.byteLength(payload),
    'Cache-Control': 'no-store',
  });
  res.end(payload);
}

function subsonic(extra = {}) {
  return { 'subsonic-response': { status: 'ok', version: '1.16.1', type: 'navidrome', serverVersion: '0.65.0 (mock)', openSubsonic: true, ...extra } };
}

function fail(res, code, message) {
  sendJson(res, { 'subsonic-response': { status: 'failed', version: '1.16.1', error: { code, message } } });
}

function list(value) {
  if (Array.isArray(value)) return value;
  return value ? [value] : [];
}

async function handle(req, res) {
  const url = new URL(req.url, BASE);
  const match = url.pathname.match(/^\/rest\/([a-z0-9]+)\.view$/i);
  if (!match) {
    res.writeHead(404, { 'Content-Type': 'text/plain' });
    res.end('Not a Subsonic endpoint');
    return;
  }
  const method = match[1];
  const params = url.searchParams;
  if (method === 'ping' && params.get('probe') === '1') {
    sendJson(res, subsonic());
    return;
  }
  const username = params.get('u');
  const salt = params.get('s');
  const token = params.get('t');
  const expected = salt ? createHash('md5').update(PASSWORD + salt).digest('hex') : '';
  if (username !== USER || !token || token !== expected) {
    fail(res, 40, 'Wrong username or password');
    return;
  }

  const allAlbums = [...albums.values()];
  const allTracks = [...tracks.values()];

  if (method === 'ping') {
    sendJson(res, subsonic());
    return;
  }

  if (method === 'getScanStatus') {
    sendJson(res, subsonic({ scanStatus: { scanning: false, count: allTracks.length, folderCount: allAlbums.length, lastScan: new Date().toISOString() } }));
    return;
  }

  if (method === 'getArtists') {
    const indexes = new Map();
    for (const artist of artists.map(artistShort)) {
      const letter = artist.name.replace(/^The\s+/i, '').charAt(0).toUpperCase();
      if (!indexes.has(letter)) indexes.set(letter, []);
      indexes.get(letter).push(artist);
    }
    sendJson(res, subsonic({ artists: { ignoredArticles: 'The', index: [...indexes.entries()].map(([name, list]) => ({ name, artist: list })) } }));
    return;
  }

  if (method === 'getArtist') {
    const artist = artists.find((item) => item.id === params.get('id'));
    if (!artist) return fail(res, 70, 'Artist not found');
    sendJson(res, subsonic({ artist: { ...artistShort(artist), album: allAlbums.filter((album) => album.artistId === artist.id).map(publicAlbum) } }));
    return;
  }

  if (method === 'getTopSongs') {
    const artistName = params.get('artist') ?? '';
    const count = Number(params.get('count') ?? 50);
    const top = allTracks
      .filter((track) => track.artist === artistName)
      .sort((left, right) => (right.playCount ?? 0) - (left.playCount ?? 0))
      .slice(0, count)
      .map(publicTrack);
    sendJson(res, subsonic({ topSongs: { song: top } }));
    return;
  }

  if (method === 'getArtistInfo2') {
    const artist = artists.find((item) => item.id === params.get('id'));
    if (!artist) return fail(res, 70, 'Artist not found');
    const similarArtist = (similarArtistIds[artist.id] ?? [])
      .map((id) => artists.find((item) => item.id === id))
      .filter(Boolean)
      .map(artistShort);
    sendJson(res, subsonic({ artistInfo2: { biography: artistBiographies[artist.id] ?? '', similarArtist } }));
    return;
  }

  if (method === 'getAlbum') {
    const album = albums.get(params.get('id'));
    if (!album) return fail(res, 70, 'Album not found');
    sendJson(res, subsonic({ album: { ...publicAlbum(album), song: album.songs.map(publicTrack) } }));
    return;
  }

  if (method === 'getAlbumList2') {
    const type = params.get('type') ?? 'alphabeticalByName';
    const order = albumOrder[type] ?? albumOrder.alphabeticalByName;
    const offset = Number(params.get('offset') ?? 0);
    const size = Number(params.get('size') ?? 20);
    sendJson(res, subsonic({ albumList2: { album: order.slice(offset, offset + size).map((id) => publicAlbum(albums.get(id))) } }));
    return;
  }

  if (method === 'search3') {
    const query = (params.get('query') ?? '').trim().toLowerCase();
    const artistCount = Number(params.get('artistCount') ?? 8);
    const albumCount = Number(params.get('albumCount') ?? 18);
    const songCount = Number(params.get('songCount') ?? 20);
    const matchedArtists = artists.map(artistShort).filter((artist) => artist.name.toLowerCase().includes(query)).slice(0, artistCount);
    const matchedAlbums = allAlbums
      .filter((album) => album.name.toLowerCase().includes(query) || album.artist.toLowerCase().includes(query) || album.genre.toLowerCase().includes(query))
      .slice(0, albumCount)
      .map(publicAlbum);
    const matchedTracks = allTracks
      .filter((track) => track.title.toLowerCase().includes(query) || track.artist.toLowerCase().includes(query) || track.album.toLowerCase().includes(query))
      .slice(0, songCount)
      .map(publicTrack);
    sendJson(res, subsonic({ searchResult3: { artist: matchedArtists, album: matchedAlbums, song: matchedTracks } }));
    return;
  }

  if (method === 'getPlaylists') {
    sendJson(res, subsonic({ playlists: { playlist: playlists.map(({ entry, ...playlist }) => playlist) } }));
    return;
  }

  if (method === 'getPlaylist') {
    const playlist = playlists.find((item) => item.id === params.get('id'));
    if (!playlist) return fail(res, 70, 'Playlist not found');
    const { entry, ...summary } = playlist;
    sendJson(res, subsonic({ playlist: { ...summary, entry: entry.map((id) => publicTrack(tracks.get(id))).filter(Boolean) } }));
    return;
  }

  if (method === 'getCoverArt') {
    const id = params.get('id') ?? '';
    const albumId = [...albums.keys()].find((key) => key === id) ?? [...albums.values()].find((album) => album.coverArt === id)?.id ?? playlists.find((playlist) => playlist.coverArt === id)?.coverArt ?? 'al-1';
    try {
      const bytes = await readFile(join(DIR, 'covers', `${albumId}.jpg`));
      res.writeHead(200, { 'Content-Type': 'image/jpeg', 'Content-Length': bytes.length, 'Cache-Control': 'no-store' });
      res.end(bytes);
    } catch {
      fail(res, 70, 'Cover not found');
    }
    return;
  }

  fail(res, 0, `Mock does not implement ${method}`);
}

createServer((req, res) => {
  handle(req, res).catch((error) => {
    console.error(error);
    res.writeHead(500, { 'Content-Type': 'text/plain' });
    res.end('Mock server error');
  });
}).listen(PORT, '127.0.0.1', () => {
  console.log(`Mock Navidrome listening on ${BASE} (user ${USER}, password ${PASSWORD})`);
});
