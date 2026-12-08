// Mensagens do idioma da página para os scripts do navegador. O layout embute só a parte
// necessária em <script type="application/json" id="holo-i18n">, então o pacote de JavaScript
// não carrega os outros idiomas.
import type { ClientMessages } from './index.ts';

let cached: ClientMessages | null = null;

export function clientMessages(): ClientMessages {
  if (!cached) cached = JSON.parse(document.getElementById('holo-i18n')?.textContent || 'null') as ClientMessages;
  return cached;
}
