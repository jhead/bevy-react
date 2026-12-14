import { createContext, useContext, type Provider } from "react";
import { useResource } from "./bridge";

/**
 * Create a theme once at module scope. The nearest Provider supplies the
 * complete theme value. Components outside a Provider receive `defaults`.
 */
export function createTheme<T>(defaults: T): {
  Provider: Provider<T>;
  useTheme: () => T;
} {
  const context = createContext(defaults);
  function useTheme(): T {
    return useContext(context);
  }
  return { Provider: context.Provider, useTheme };
}

/** Primary Bevy window size in logical pixels and its physical scale factor. */
export interface Viewport {
  readonly width: number;
  readonly height: number;
  readonly scaleFactor: number;
}

/** Subscribe to primary window changes. Returns null until the host publishes a size. */
export function useViewport(): Viewport | null {
  return useResource<Viewport | null>("bevy-react:viewport", null);
}
