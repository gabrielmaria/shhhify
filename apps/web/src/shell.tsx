import { useEffect } from 'preact/hooks';
import type { ComponentChildren } from 'preact';
import {
  Compass,
  Disc3,
  Download,
  Home,
  ListMusic,
  Search,
  Settings,
  Users,
} from 'lucide-preact';
import { useConnection } from './connection';
import { PlayerBar } from './player-bar';
import { Link } from './router';

interface NavItem {
  href: string;
  label: string;
  icon: typeof Home;
  active: (path: string) => boolean;
}

const PRIMARY_NAV: NavItem[] = [
  { href: '/', label: 'Home', icon: Home, active: (path) => path === '/' },
  { href: '/discover', label: 'Discover', icon: Compass, active: (path) => path.startsWith('/discover') },
  { href: '/search', label: 'Search', icon: Search, active: (path) => path.startsWith('/search') },
  { href: '/artists', label: 'Artists', icon: Users, active: (path) => path.startsWith('/artists') },
  { href: '/albums', label: 'Albums', icon: Disc3, active: (path) => path.startsWith('/albums') },
  { href: '/playlists', label: 'Playlists', icon: ListMusic, active: (path) => path.startsWith('/playlists') },
  { href: '/downloads', label: 'Downloads', icon: Download, active: (path) => path.startsWith('/downloads') },
];

const MOBILE_NAV: NavItem[] = [
  { href: '/', label: 'Home', icon: Home, active: (path) => path === '/' },
  { href: '/discover', label: 'Discover', icon: Compass, active: (path) => path.startsWith('/discover') },
  { href: '/search', label: 'Search', icon: Search, active: (path) => path.startsWith('/search') },
  { href: '/artists', label: 'Artists', icon: Users, active: (path) => path.startsWith('/artists') },
  { href: '/albums', label: 'Albums', icon: Disc3, active: (path) => path.startsWith('/albums') },
  { href: '/playlists', label: 'Playlists', icon: ListMusic, active: (path) => path.startsWith('/playlists') },
  { href: '/downloads', label: 'Downloads', icon: Download, active: (path) => path.startsWith('/downloads') },
];

export function Brand({ compact = false }: { compact?: boolean }) {
  return (
    <Link class={`brand${compact ? ' brand--compact' : ''}`} href="/" aria-label="Shhhhify home">
      <img class="brand__logo" src="/logo-white.png" alt="" aria-hidden="true" draggable={false} />
    </Link>
  );
}

function ConnectionCard({ path }: { path: string }) {
  const { status, loading, serviceError } = useConnection();

  let tone: 'ok' | 'warn' | 'idle' | 'bad' = 'idle';
  let label = 'Checking Navidrome';
  if (serviceError) {
    tone = 'bad';
    label = 'Local service offline';
  } else if (!loading && status) {
    if (status.connected) {
      tone = 'ok';
      const version = status.server?.serverVersion?.split(/\s+/)[0];
      label = version ? `Navidrome ${version}` : 'Navidrome connected';
    } else if (status.configured) {
      tone = 'warn';
      label = 'Navidrome out of reach';
    } else {
      tone = 'idle';
      label = 'Not connected';
    }
  }

  return (
    <Link
      class={`connection-card${path.startsWith('/settings') ? ' connection-card--active' : ''}`}
      href="/settings"
      aria-label={`${label}. Open connection settings.`}
    >
      <span class={`status-dot status-dot--${tone}`} aria-hidden="true" />
      <span class="connection-card__copy">
        <small>Library source</small>
        <strong>{label}</strong>
      </span>
      <Settings size={16} strokeWidth={1.7} aria-hidden="true" />
    </Link>
  );
}

function SideNavigation({ path }: { path: string }) {
  return (
    <nav class="side-nav" aria-label="Primary">
      <p class="side-nav__label">Listen</p>
      <ul>
        {PRIMARY_NAV.map((item) => {
          const Icon = item.icon;
          const active = item.active(path);
          return (
            <li key={item.href}>
              <Link class={`side-link${active ? ' is-active' : ''}`} href={item.href} aria-current={active ? 'page' : undefined}>
                <Icon size={19} strokeWidth={active ? 2 : 1.7} aria-hidden="true" />
                <span>{item.label}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

function MobileTopbar({ path }: { path: string }) {
  const settingsActive = path.startsWith('/settings');
  return (
    <header class="mobile-bar">
      <Brand />
      <Link
        class={`mobile-bar__settings${settingsActive ? ' is-active' : ''}`}
        href="/settings"
        aria-label="Connection settings"
        aria-current={settingsActive ? 'page' : undefined}
      >
        <Settings size={19} strokeWidth={1.8} aria-hidden="true" />
      </Link>
    </header>
  );
}

function MobileNavigation({ path }: { path: string }) {
  return (
    <nav class="mobile-nav" aria-label="Primary mobile">
      {MOBILE_NAV.map((item) => {
        const Icon = item.icon;
        const active = item.active(path);
        return (
          <Link
            class={`mobile-nav__link${active ? ' is-active' : ''}`}
            href={item.href}
            key={item.href}
            aria-current={active ? 'page' : undefined}
          >
            <Icon size={20} strokeWidth={active ? 2.1 : 1.65} aria-hidden="true" />
            <span>{item.label}</span>
          </Link>
        );
      })}
    </nav>
  );
}

export function AppShell({ path, children }: { path: string; children: ComponentChildren }) {
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [path]);

  return (
    <div class="app-frame">
      <a class="skip-link" href="#main-content">
        Skip to content
      </a>
      <aside class="sidebar">
        <div class="sidebar__top">
          <Brand />
        </div>
        <SideNavigation path={path} />
        <div class="sidebar__footer">
          <ConnectionCard path={path} />
          <p class="sidebar__fineprint">
            Your music stays in Navidrome. Shhhhify only brings it into focus.
          </p>
        </div>
      </aside>
      <MobileTopbar path={path} />
      <main id="main-content" class="app-main" tabIndex={-1}>
        <div class="route-frame" key={path}>
          {children}
        </div>
      </main>
      <PlayerBar />
      <MobileNavigation path={path} />
    </div>
  );
}
