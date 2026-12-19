import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { applySkinAttribute, connectionSettings } from './lib/jjdlp-storage.svelte';

applySkinAttribute(connectionSettings.value.skin);

mount(App, { target: document.getElementById('app')! });
