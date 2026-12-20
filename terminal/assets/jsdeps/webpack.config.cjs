const path = require('path');
const webpack = require('webpack');
const MinimizerPlugin = require('minimizer-webpack-plugin');

module.exports = {
    mode: 'production',
    entry: './src/index.js',
    output: {
        filename: 'jsdeps.js',
        path: path.resolve(__dirname, 'dist'),
        library: 'JsDeps',
        libraryTarget: 'window',
    },
    resolve: {
        extensions: ['.js']
    },
    optimization: {
        // Webpack's built-in minifier shadows micromark's construct map with
        // a local binding, making Milkdown 7.26 fail during initialization.
        minimizer: [new MinimizerPlugin({ minify: MinimizerPlugin.terserMinify })],
    },
    module: {
        rules: [
            {
                test: /\.css$/i,
                sideEffects: true,
                use: ['style-loader', 'css-loader'],
            },
        ],
    },
    plugins: [
        new webpack.optimize.LimitChunkCountPlugin({ maxChunks: 1 }),
    ],
};
