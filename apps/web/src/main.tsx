import { render } from 'preact';
import { App } from './App';
import './styles.css';
import './artist.css';

const root = document.getElementById('app');
if (root) render(<App />, root);
