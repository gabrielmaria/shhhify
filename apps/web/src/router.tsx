import { useEffect, useState } from 'preact/hooks';
import type { ComponentChildren, MouseEventHandler, TargetedMouseEvent } from 'preact';

export interface LocationState {
  path: string;
  search: string;
}

const NAVIGATE_EVENT = 'shhhhify:navigate';

export function navigate(href: string, options: { replace?: boolean } = {}): void {
  const url = new URL(href, window.location.origin);
  const next = `${url.pathname}${url.search}${url.hash}`;
  if (options.replace) {
    window.history.replaceState({}, '', next);
  } else if (next !== `${window.location.pathname}${window.location.search}${window.location.hash}`) {
    window.history.pushState({}, '', next);
  }
  window.dispatchEvent(new Event(NAVIGATE_EVENT));
}

export function useLocation(): LocationState {
  const [location, setLocation] = useState<LocationState>({
    path: window.location.pathname,
    search: window.location.search,
  });

  useEffect(() => {
    const update = () =>
      setLocation({ path: window.location.pathname, search: window.location.search });
    window.addEventListener('popstate', update);
    window.addEventListener(NAVIGATE_EVENT, update);
    return () => {
      window.removeEventListener('popstate', update);
      window.removeEventListener(NAVIGATE_EVENT, update);
    };
  }, []);

  return location;
}

type LinkProps = {
  href: string;
  children: ComponentChildren;
  class?: string;
  replace?: boolean;
  onClick?: MouseEventHandler<HTMLAnchorElement>;
  'aria-label'?: string;
  'aria-current'?: 'page' | 'step' | 'location' | 'date' | 'time' | 'true';
  title?: string;
  target?: string;
  rel?: string;
};

export function Link({ href, onClick, replace, children, ...rest }: LinkProps) {
  const handleClick = (event: TargetedMouseEvent<HTMLAnchorElement>) => {
    onClick?.(event);
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.altKey ||
      event.ctrlKey ||
      event.shiftKey ||
      rest.target === '_blank'
    ) {
      return;
    }
    if (!href.startsWith('/')) return;
    event.preventDefault();
    navigate(href, { replace });
  };

  return (
    <a href={href} onClick={handleClick} {...rest}>
      {children}
    </a>
  );
}
