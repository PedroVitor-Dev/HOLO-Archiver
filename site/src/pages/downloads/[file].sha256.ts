// Publica um .sha256 ao lado de cada arquivo de public/downloads, no formato do sha256sum.
import type { APIRoute, GetStaticPaths } from 'astro';
import { publishedFiles } from '../../lib/downloads.ts';

export const getStaticPaths: GetStaticPaths = async () =>
  (await publishedFiles()).map((item) => ({ params: { file: item.file }, props: { sha256: item.sha256 } }));

export const GET: APIRoute = ({ params, props }) =>
  new Response(`${props.sha256}  ${params.file}\n`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
