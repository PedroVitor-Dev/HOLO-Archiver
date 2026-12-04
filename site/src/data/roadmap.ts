// Roadmap exibido no site. Mude status, textos e exemplos aqui; as cenas leem estes dados.
// Todos os arquivos, nomes, tamanhos e percentuais das cenas são fictícios.

export type Status = 'disponivel' | 'parcial' | 'em-desenvolvimento' | 'planejado' | 'pesquisa';

export const statuses: Record<Status, { label: string; meaning: string }> = {
  disponivel: { label: 'Disponível', meaning: 'Já saiu numa versão.' },
  parcial: { label: 'Parcial', meaning: 'Uma parte já saiu numa versão.' },
  'em-desenvolvimento': { label: 'Em desenvolvimento', meaning: 'Existe em código, sem versão lançada.' },
  planejado: { label: 'Planejado', meaning: 'Está nos planos, sem código.' },
  pesquisa: { label: 'Pesquisa', meaning: 'Proposta a validar antes de qualquer promessa.' },
};

export type SceneId = 'mount' | 'snapshots' | 'p2p' | 'chameleon' | 'search' | 'vault' | 'mcp';

export interface RoadmapItem {
  id: SceneId;
  title: string;
  status: Status;
  /** Frase de benefício. */
  benefit: string;
  /** Frase de funcionamento. */
  how: string;
  /** Situação real no projeto. */
  note: string;
  action: string;
}

export const roadmap: RoadmapItem[] = [
  {
    id: 'mount',
    title: 'Disco virtual',
    status: 'disponivel',
    benefit: 'Use os arquivos de um .holo em qualquer programa, sem extrair nada.',
    how: 'O HOLO monta o arquivo com WinFsp no Windows ou FUSE no Linux e lê os blocos que cada programa pede.',
    note: 'O Studio monta para leitura no Windows. A CLI também permite editar e publicar as alterações no .holo com --write.',
    action: 'Montar projeto.holo',
  },
  {
    id: 'snapshots',
    title: 'Snapshots incrementais',
    status: 'parcial',
    benefit: 'Guarde várias versões de uma pasta no mesmo arquivo e volte a qualquer uma.',
    how: 'Cada versão nova reaproveita os blocos iguais aos das anteriores e grava só o que mudou.',
    note: 'O formato 0.8 grava gerações incrementais. A captura explícita, o histórico por data e a restauração já foram implementados para uma próxima versão.',
    action: 'Escolha uma versão na linha do tempo',
  },
  {
    id: 'p2p',
    title: 'Compartilhamento P2P',
    status: 'planejado',
    benefit: 'Mande um .holo grande direto para outra pessoa, sem servidor no meio.',
    how: 'Cada bloco viaja com o próprio hash. Se a conexão cair, a transferência continua do último bloco conferido.',
    note: 'Ideia em estudo. Transporte, descoberta e confiança entre computadores ainda precisam ser definidos.',
    action: 'Iniciar transferência',
  },
  {
    id: 'chameleon',
    title: 'Modo Camaleão',
    status: 'em-desenvolvimento',
    benefit: 'Proteja mais o que é insubstituível e gaste menos espaço com o que dá para baixar de novo.',
    how: 'A redundância RaptorQ muda conforme o tipo de arquivo. Blocos compartilhados seguem a prioridade mais alta.',
    note: 'Já implementado no código para a próxima versão. A cena mostra as três metas de paridade antes dos metadados e da margem.',
    action: 'Ajuste a prioridade do documento e do vídeo',
  },
  {
    id: 'search',
    title: 'Busca semântica e OCR offline',
    status: 'parcial',
    benefit: 'Encontre um arquivo pelo que ele diz, mesmo sem lembrar o nome.',
    how: 'Um índice gravado no próprio .holo responde sem internet. O OCR levaria a busca ao texto das imagens.',
    note: 'A busca por conceitos já funciona em TXT, Markdown, logs, CSV, JSON e JSONL. Ler texto em imagens (OCR) ainda é plano.',
    action: 'Buscar “comprovante da farmácia”',
  },
  {
    id: 'vault',
    title: 'Criptografia pós-quântica e Cofre Duplo',
    status: 'pesquisa',
    benefit: 'Um só arquivo com dois acessos separados, em que cada senha abre apenas o próprio conteúdo.',
    how: 'Cada acesso teria a própria chave, protegida por um algoritmo pós-quântico padronizado, como o ML-KEM.',
    note: 'Proposta de pesquisa. Hoje o .holo não tem criptografia: quem tem o arquivo lê o conteúdo. Nenhuma garantia de segurança vale antes de especificação pública, implementação e auditoria independente.',
    action: 'Alterne entre Acesso A e Acesso B',
  },
  {
    id: 'mcp',
    title: 'Integração MCP',
    status: 'planejado',
    benefit: 'Deixe um assistente de IA consultar um .holo sem extrair nada.',
    how: 'Um servidor MCP local ofereceria listar, buscar e ler trechos do arquivo. O agente recebe só o que pede.',
    note: 'Nada disso existe no HOLO ainda. O terminal da cena é ilustrativo.',
    action: 'Resumir erros de conexão',
  },
];

// Dados das cenas

export interface MountFile {
  name: string;
  size: string;
  text?: string;
  image?: string;
}

export const mountScene = {
  archive: 'projeto.holo',
  drive: 'H:',
  volume: 'projeto',
  root: [
    {
      name: 'documentos',
      files: [
        {
          name: 'ata-reuniao.txt',
          size: '3 KB',
          text: 'Ata da reunião de 14/11\n\nPresentes: equipe de obra e arquitetura.\n\n1. Fachada aprovada com a versão B.\n2. Orçamento revisado até sexta.\n3. Próxima visita ao terreno: 21/11.',
        },
        {
          name: 'orcamento.csv',
          size: '12 KB',
          text: 'item;quantidade;valor\nCimento;40;1.480,00\nAreia (m³);6;720,00\nTijolos;3.000;2.250,00\nMão de obra;1;9.800,00',
        },
      ],
    },
    {
      name: 'fotos',
      files: [{ name: 'orla.jpg', size: '3,1 MB', image: 'demo/orla.jpg' }],
    },
  ] as { name: string; files: MountFile[] }[],
  rootFiles: [
    {
      name: 'LEIA-ME.txt',
      size: '1 KB',
      text: 'Projeto da casa de praia.\nTudo aqui é lido direto do projeto.holo, sem extrair.',
    },
  ] as MountFile[],
};

export type SnapshotFileState = 'novo' | 'alterado' | 'igual' | 'removido';

export const snapshotScene = {
  archive: 'escritorio.holo',
  versions: [
    {
      label: 'v1',
      date: '2 set.',
      files: [
        ['notas.md', 'novo'],
        ['orcamento.xlsx', 'novo'],
        ['rascunho.docx', 'novo'],
      ],
      // n = bloco novo, r = bloco reaproveitado de uma versão anterior
      blocks: 'nnnnnnnnnnnnnnnnnn',
    },
    {
      label: 'v2',
      date: '9 set.',
      files: [
        ['notas.md', 'igual'],
        ['orcamento.xlsx', 'alterado'],
        ['rascunho.docx', 'igual'],
      ],
      blocks: 'rrrrrrnnrrrrrrrrrr',
    },
    {
      label: 'v3',
      date: '16 set.',
      files: [
        ['notas.md', 'alterado'],
        ['orcamento.xlsx', 'igual'],
        ['rascunho.docx', 'igual'],
        ['fotos/obra-01.jpg', 'novo'],
        ['fotos/obra-02.jpg', 'novo'],
      ],
      blocks: 'rnrrrrrrrrrrrrrrrrnnnnnn',
    },
    {
      label: 'v4',
      date: '23 set.',
      files: [
        ['notas.md', 'igual'],
        ['orcamento.xlsx', 'igual'],
        ['rascunho.docx', 'removido'],
        ['fotos/obra-01.jpg', 'igual'],
        ['fotos/obra-02.jpg', 'igual'],
        ['contrato-final.pdf', 'novo'],
      ],
      blocks: 'rrrrrrrrrrrrrrrrrrrrnnn',
    },
  ] as { label: string; date: string; files: [string, SnapshotFileState][]; blocks: string }[],
};

export const p2pScene = {
  file: 'fotos-casamento.holo',
  size: '3,8 GB',
  blocks: 40,
  /** Duração da transferência completa na cena, em milissegundos. */
  durationMs: 9000,
  from: 'Seu computador',
  to: 'Computador da Ana',
};

export const chameleonScene = {
  // Percentuais de exemplo para cada prioridade.
  levels: [
    { id: 'baixa', label: 'Baixa', percent: 3 },
    { id: 'normal', label: 'Normal', percent: 10 },
    { id: 'alta', label: 'Alta', percent: 20 },
  ],
  types: [
    { id: 'documento', label: 'Documentos', control: 'Prioridade do documento', level: 'normal' },
    { id: 'foto', label: 'Fotos', level: 'normal' },
    { id: 'video', label: 'Vídeos', control: 'Prioridade do vídeo', level: 'normal' },
    { id: 'outro', label: 'Outros', level: 'baixa' },
  ] as { id: string; label: string; control?: string; level: string }[],
};

export const searchScene = {
  archive: 'casa.holo',
  query: 'comprovante da farmácia',
  results: [
    {
      path: 'recibos/2026-03-farmacia.jpg',
      kind: 'ocr' as const,
      tag: 'Conceito: texto lido na imagem',
    },
    {
      path: 'financas/gastos-marco.md',
      kind: 'text' as const,
      tag: 'Disponível hoje: busca por conceitos',
      snippet: 'Guardei o comprovante da farmácia junto com as notas de março, na pasta de recibos.',
    },
  ],
  receipt: {
    store: 'Drogaria Bem Viver',
    lines: ['CNPJ 00.000.000/0001-00', 'COMPROVANTE DE VENDA', '12/03/2026 18:42'],
    items: [
      ['Dipirona 500 mg', '12,90'],
      ['Protetor solar FPS 50', '34,90'],
    ],
    total: '47,80',
    highlight: 'COMPROVANTE DE VENDA',
  },
};

export const vaultScene = {
  archive: 'cofre.holo',
  accesses: [
    {
      id: 'a',
      label: 'Acesso A',
      files: ['trabalho/contrato-prestacao.pdf', 'trabalho/notas-fiscais-2026.zip', 'trabalho/horas-novembro.csv'],
    },
    {
      id: 'b',
      label: 'Acesso B',
      files: ['pessoal/diario.md', 'pessoal/exames-2026.pdf', 'pessoal/fotos-familia/'],
    },
  ],
};

export const mcpScene = {
  archive: 'projeto.holo',
  prompt: 'Resumir erros de conexão',
  lines: [
    { who: 'agente', text: 'Resumir os erros de conexão em projeto.holo' },
    { who: 'mcp', text: 'holo_search(arquivo="projeto.holo", consulta="erro de conexão")' },
    { who: '', text: '3 trechos em logs/api-2026-11-28.log e logs/api-2026-11-29.log' },
    { who: 'mcp', text: 'holo_read(entrada="logs/api-2026-11-28.log", bytes=48210..49018)' },
    { who: '', text: '14:02:11 ERROR db: connection refused (10.0.4.12:5432)' },
    { who: '', text: '14:02:41 ERROR db: timeout after 30s' },
    { who: 'mcp', text: 'holo_read(entrada="logs/api-2026-11-29.log", bytes=1024..1490)' },
    { who: '', text: '09:15:03 WARN  retrying db connection (3/5)' },
    {
      who: 'agente',
      text: 'Três falhas de conexão com o banco 10.0.4.12, todas depois da troca de senha de 28/11, às 14h. O serviço voltou sozinho em 29/11. Nenhum arquivo foi extraído.',
    },
  ],
};
