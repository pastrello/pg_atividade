# Changelog

## 0.2.2 — candidata

- Coluna Consulta em hh:mm:ss, horas acumuladas acima de 24 h, segundos inteiros truncados e precisão anterior no tooltip. Cabeçalho e largura ajustados; ordenação, filtro >1s e cores mantêm duração numérica original.
- Instalador Windows x64 Inno Setup, por usuário sem elevação, atalhos, desinstalador, mesmo AppId para reinstalação/upgrade, perfis e Credential Manager preservados. Edição portátil mantida. CI gera instalador versionado e SHA-256 e testa instalação, reinstalação e desinstalação.
- Teste de formatação e documentação. Sem assinatura digital.

## 0.2.1 — candidata

- Ícone próprio azul/verde, banco de dados e pulso de atividade; ICO 16–256 px no executável Windows e RGBA 64 px na janela. Recurso criado em build, sem biblioteca gráfica adicional em runtime.
- Cache de índices de linhas filtradas/ordenadas por snapshot e parâmetros; normalização do filtro uma vez, filtros baratos primeiro; chaves de ordenação I/O por PID calculadas uma vez por linha.
- Prepared statement persistente de atividade por conexão, evita preparar novamente em cada amostra. Baseline de métricas sem clone integral do mapa. Timer visual de 1 s em vez de 500 ms, workers ainda solicitam redesenho ao publicar amostras.
- Testes de cache e preservação de ordenação. Ganhos de CPU/memória e rede ainda não medidos.

## 0.2.0 — candidata

- Botão Queries > 1s: somente client backend ativo com duração estritamente superior a 1 s; filtro combinado com os demais.
- Métricas SQL de instância: TPS, commits, rollbacks, cache hit por intervalo, temporários e deadlocks; WAL PG14+, I/O agregado PG16+, I/O por PID PG18+ (até 128 ativos). Sem SSH/agent/extensão.
- Taxas por tempo monotônico real, baselines por chave/reset, descarte de resets, regressões, mudanças de membros e lacunas longas; dados ausentes exibidos como —.
- Testes unitários de taxas e filtro; matriz CI SQL por versão.

## 0.1.1 — candidata

- Tema escuro com maior contraste; destaque verde >=2 s, amarelo >=5 s, vermelho >=10 s para consultas ativas de client backend.
- Menu de contexto no PID e SQL, cópia e salvamento SQL UTF-8 sem sobrescrever.
- Cancelamento sem TLS exige confirmação adicional por ação e confirmação do PID; encerramento continua exigindo TLS. Auditoria distingue transporte e revalidação de instância desde a seleção.
- Testes de limiares e transporte.

## 0.1.0 — 2026-11-26 (candidata, não validada)

- Interface egui, perfis locais, tema claro/escuro, gerenciamento simultâneo de conexões, TLS com CA adicional.
- Coleta de sessões, identificação de privilégios, filtro, ordenação, detalhes, pausa e cadeia textual de locks.
- Modo administrativo experimental com cancelamento/encerramento, confirmação de PID, revalidação e auditoria local.
- Scripts de build e CI; testes unitários e SQL de laboratório preparados, ainda não executados.
