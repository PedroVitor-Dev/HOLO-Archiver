// Medição publicada em docs/desempenho-contra-rar.md, seção "Entrega 4 · Contêiner 0.7 na CLI".
// Atualize junto com o documento. O site só publica números com o contexto do teste e o link
// para o protocolo, que qualquer pessoa pode conferir e repetir.

export const rarComparison = {
  title: 'Onde o RAR ainda ganha',
  summary:
    'Na bancada, o RAR gerou arquivos menores nas seis famílias medidas. A meta do projeto é ficar pelo menos 25% abaixo dele em texto, código e logs, sem desligar a proteção.',
  context:
    'HOLO 1.1.0 com a proteção normal contra o RAR 7.23 com -m5 -s -rr10%, em uma rodada com cache quente, num Ryzen 7 5700X com Windows 11. Os dois reservam orçamentos de reparo parecidos, mas a capacidade de recuperação não foi comparada nesta rodada.',
  columns: ['Família', 'HOLO 0.7', 'RAR sólido', 'HOLO ÷ RAR'],
  rows: [
    { family: 'Misto', holo: '417.897 B', rar: '364.842 B', ratio: '1,15×' },
    { family: 'Arquivos pequenos', holo: '2.560.899 B', rar: '1.410.432 B', ratio: '1,82×' },
    { family: 'Versões', holo: '308.332 B', rar: '75.914 B', ratio: '4,06×' },
    { family: 'Registros', holo: '2.086.423 B', rar: '1.987.790 B', ratio: '1,05×' },
    { family: 'Mídia', holo: '11.569.054 B', rar: '11.375.162 B', ratio: '1,02×' },
    { family: 'Alta entropia', holo: '37.705.192 B', rar: '37.079.560 B', ratio: '1,02×' },
  ],
};
