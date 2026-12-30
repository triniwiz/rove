import { defineConfig, mergeConfig } from 'vite';
import { vueConfig } from '@nativescript/vite/vue';
import { protect, restore } from './postcss-masonkit.mjs';

export default defineConfig(({ mode }) => {
  // Lets Tailwind layout utilities (flex, grid, gap, max-w, ...) reach MasonKit
  // views. `protect` has to run before @nativescript/tailwind strips them, and
  // vueConfig brings that along, so it goes in front of vueConfig's plugins.
  const base = mergeConfig({ css: { postcss: { plugins: [protect()] } } }, vueConfig({ mode }));
  return mergeConfig(base, {
    optimizeDeps: {
      // MasonKit must load as a single instance over the HMR server. If Vite
      // pre-bundles a subpath (e.g. `/vue`), that copy is routed to the vendor
      // bundle, where MasonKit is deliberately absent, and its exports come
      // back undefined ("installMasonKit is not a function").
      exclude: [
        '@triniwiz/nativescript-masonkit',
        '@triniwiz/nativescript-masonkit/vue',
        '@triniwiz/nativescript-masonkit/web',
        '@triniwiz/nativescript-masonkit/elements',
      ],
    },
    css: {
      postcss: {
        plugins: [restore()],
      },
    },
  });
});
