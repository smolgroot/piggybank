import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'piggybank',
  description: 'Agents pay twice for repeated tool output; piggybank swaps repeats for a one-line Marker',
  base: '/piggybank/',
  srcExclude: ['adr/**', 'agents/**'],
  // Dead links fail the build by default, so ignoreDeadLinks is left unset.
  themeConfig: {
    nav: [
      { text: 'How it works', link: '/how-it-works' },
      { text: 'Lossless', link: '/lossless' },
      { text: 'Sessions', link: '/sessions' },
      { text: 'Harnesses', link: '/harnesses' },
      { text: 'Safety rails', link: '/safety-rails' },
      { text: 'Configuration', link: '/configuration' },
      { text: 'stats', link: '/stats' },
      { text: 'bill', link: '/bill' },
      { text: 'Build', link: '/build' },
    ],
  },
})
