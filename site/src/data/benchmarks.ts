// Medição publicada em docs/desempenho-contra-rar.md, seção "Entrega 4 · Contêiner 0.7 na CLI".
// Atualize junto com o documento. O site só publica números com o contexto do teste e o link
// para o protocolo, que qualquer pessoa pode conferir e repetir. Os textos ficam nas mensagens,
// na chave benchmarks.

export type BenchmarkFamily = 'mixed' | 'small' | 'versions' | 'logs' | 'media' | 'entropy';

/** Bytes finais de cada família: HOLO 0.7 com a proteção normal e RAR sólido com 10% de recuperação. */
export const rarRows: { family: BenchmarkFamily; holo: number; rar: number }[] = [
  { family: 'mixed', holo: 417_897, rar: 364_842 },
  { family: 'small', holo: 2_560_899, rar: 1_410_432 },
  { family: 'versions', holo: 308_332, rar: 75_914 },
  { family: 'logs', holo: 2_086_423, rar: 1_987_790 },
  { family: 'media', holo: 11_569_054, rar: 11_375_162 },
  { family: 'entropy', holo: 37_705_192, rar: 37_079_560 },
];
