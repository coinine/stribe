import React from 'react';
import ReactDOM from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import '@fontsource-variable/inter';
import '@fontsource-variable/jetbrains-mono';
import './index.css';
import { App } from './App';
import { ToastProvider } from './components/Toast';
import { initFormValidationSync } from './lib/formValidation';
import { I18nProvider } from './lib/i18n';
import { RouterProvider } from './lib/router';

initFormValidationSync();

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      refetchOnWindowFocus: false,
      retry: 1,
    },
  },
});

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <I18nProvider>
        <RouterProvider>
          <ToastProvider>
            <App />
          </ToastProvider>
        </RouterProvider>
      </I18nProvider>
    </QueryClientProvider>
  </React.StrictMode>,
);
