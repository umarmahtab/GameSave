import { createRequire } from 'node:module';
import { join } from 'node:path';

const dependencyRoot = process.env.GAMESAVE_NODE_MODULES_ROOT;
const require = dependencyRoot ? createRequire(join(dependencyRoot, 'package.json')) : null;

export default {
  base: './',
  resolve: {
    alias: require ? {
      'react/jsx-runtime': require.resolve('react/jsx-runtime'),
      'react/jsx-dev-runtime': require.resolve('react/jsx-dev-runtime'),
      react: require.resolve('react'),
      'react-dom/client': require.resolve('react-dom/client')
    } : {}
  }
};

