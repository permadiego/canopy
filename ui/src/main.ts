import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { warmText } from './lib/render.ts';

const app = mount(App, { target: document.getElementById('app')! });

// El mapa no existe hasta el primer escaneo: los glifos se calientan ya, en tiempo ocioso
warmText(window.devicePixelRatio || 1);

export default app;
