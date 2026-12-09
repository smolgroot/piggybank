import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'piggybank',
  description: 'Lossless token savings for coding agents',
  base: '/piggybank/',
  srcExclude: ['adr/**', 'agents/**'],
  ignoreDeadLinks: false,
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
