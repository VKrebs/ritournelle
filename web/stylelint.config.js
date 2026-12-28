// What keeps the look easy to change: every value comes from `src/styles/tokens.css`, and no style
// reaches beyond its component. CONTRIBUTING.md says where a look is changed.
import ours from "./scripts/style-rules.ts";

const strictValue = "scale-unlimited/declaration-strict-value";

// The widths that the browser has words for, and the colours of the system.
const ownValues =
  /(?<![-\w])(thin|medium|thick|canvas|canvastext|linktext|visitedtext|activetext|buttonface|buttontext|buttonborder|field|fieldtext|highlight|highlighttext|selecteditem|selecteditemtext|mark|marktext|graytext|accentcolor|accentcolortext)(?![-\w])/i;

export default {
  plugins: ["stylelint-declaration-strict-value", ...ours],
  rules: {
    // Values come from tokens.css.
    "color-no-hex": true,
    "color-named": "never",
    "function-disallowed-list": [
      "rgb",
      "rgba",
      "hsl",
      "hsla",
      "hwb",
      "lab",
      "lch",
      "oklab",
      "oklch",
      "color",
      "color-mix",
      "light-dark",
      "contrast-color",
    ],
    // No lengths, in any declaration. A media query is not one, and cannot read a variable.
    "declaration-property-unit-allowed-list": { "/.*/": ["%", "fr", "deg", "s", "ms"] },
    // What can be given without a unit, or with a word.
    [strictValue]: [
      [
        "/color$/",
        "background",
        "fill",
        "stroke",
        "font",
        "font-family",
        "font-size",
        "font-weight",
        "line-height",
        "/radius$/",
        "/^border.*width$/",
      ],
      {
        ignoreValues: ["0", "none", "inherit", "transparent", "currentColor"],
        ignoreFunctions: false,
        disableFix: true,
      },
    ],
    "ritournelle/known-variables": true,
    "ritournelle/variables-in-tokens": true,

    // A style stays in its component.
    "selector-max-type": 0,
    "selector-max-universal": 0,
    "selector-max-id": 0,
    "selector-pseudo-class-disallowed-list": ["global", "root"],
    // Every selector starts with a class, or with `&` inside one.
    "selector-disallowed-list": [
      ["/^(?![.&])/"],
      { splitList: true, ignore: ["keyframe-selectors"] },
    ],
    // `@value` of CSS modules would name values outside the tokens.
    "at-rule-disallowed-list": ["font-face", "import", "property", "scope", "value"],
    "ritournelle/nested-ampersand": true,
    "ritournelle/modules": true,

    // "start" and "end" work for every writing direction.
    "property-disallowed-list": [
      "/(^|-)(left|right)(-|$)/",
      // No shadows, and only the two weights of the tokens.
      "/(^|-)(box|text)-shadow$/",
      "font-variation-settings",
    ],
    "declaration-property-value-disallowed-list": {
      "/.*/": ["/(?<![-\\w])(left|right)(?![-\\w])/"],
      // Only classes of the same file are composed.
      composes: ["/\\sfrom\\s/"],
      // Words are written in the language files.
      content: ["/^(?!(\"\"|''|none)$)/"],
      // The keyboard's place must stay visible.
      "/^outline(-style|-width)?$/": ["/(^|\\s)(none|0)(\\s|$)/"],
      "/^(-\\w+-)?(border|outline|text-decoration)/": [ownValues],
    },
    // A fourth value is the left side alone.
    "declaration-property-max-values": {
      margin: 3,
      padding: 3,
      inset: 3,
      "scroll-margin": 3,
      "scroll-padding": 3,
      "border-width": 3,
      "border-style": 3,
      "border-color": 3,
    },

    "declaration-no-important": true,
    "ritournelle/screen-widths": true,
  },
  overrides: [
    {
      // Where the values are given.
      files: ["src/styles/tokens.css"],
      rules: {
        // The typefaces are brought in here, so that one file names them.
        "at-rule-disallowed-list": ["font-face", "property", "scope", "value"],
        "color-no-hex": null,
        "color-named": null,
        "function-disallowed-list": null,
        "declaration-property-unit-allowed-list": null,
        [strictValue]: null,
        "ritournelle/variables-in-tokens": null,
        "selector-pseudo-class-disallowed-list": ["global"],
        "selector-disallowed-list": null,
      },
    },
    {
      // What plain elements look like.
      files: ["src/styles/base.css"],
      rules: {
        "selector-max-type": null,
        "selector-max-universal": null,
        "selector-disallowed-list": null,
      },
    },
  ],
};
