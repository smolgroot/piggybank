import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'piggybank',
  description: 'Agents pay twice for repeated tool output; piggybank swaps repeats for a one-line Marker',
  base: '/piggybank/',
  srcExclude: ['adr/**', 'agents/**'],
  // Dead links fail the build by default, so ignoreDeadLinks is left unset.
  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: '/piggybank/coin.svg' }]],
  themeConfig: {
    logo: '/coin.svg',
    nav: [{ text: 'GitHub', link: 'https://github.com/smolgroot/piggybank' }],
    sidebar: [
      {
        text: 'Start here',
        items: [
          { text: 'Install', link: '/install' },
          { text: 'Harnesses', link: '/harnesses' },
        ],
      },
      {
        text: 'Understand',
        items: [
          { text: 'How it works', link: '/how-it-works' },
          { text: 'Lossless', link: '/lossless' },
          { text: 'Sessions', link: '/sessions' },
          { text: 'Safety rails', link: '/safety-rails' },
        ],
      },
      {
        text: 'Reference',
        items: [
          { text: 'Configuration', link: '/configuration' },
          { text: 'stats', link: '/stats' },
          { text: 'bill', link: '/bill' },
        ],
      },
      { text: 'Contribute', items: [{ text: 'Build', link: '/build' }] },
    ],
    socialLinks: [
      { icon: 'github', link: 'https://github.com/smolgroot/piggybank', ariaLabel: 'GitHub' },
      { icon: 'rust', link: 'https://crates.io/crates/piggybank', ariaLabel: 'crates.io' },
      { icon: 'npm', link: 'https://www.npmjs.com/package/@smolgroot/piggybank', ariaLabel: 'npm' },
      { icon: 'vercel', link: 'https://skills.sh/smolgroot/piggybank/piggybank', ariaLabel: 'skills.sh' },
    ],
  },
})
