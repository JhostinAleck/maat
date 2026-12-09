# Visión

> Versión en inglés (principal): [../VISION.md](../VISION.md)

MAAT es un motor de gobernanza y verificación para repositorios donde agentes de código autónomos y personas escriben código juntos. Su principio es **autonomía mediante corrección verificable**: cuanto más pueda demostrarse de forma determinista, menos revisión manual se necesita.

GESSO gestiona la intención (misiones, criterios, responsabilidad). MAAT gestiona las restricciones, la verificación y las garantías. Son independientes: MAAT no depende de GESSO.

## Qué hace diferente a MAAT

La mayoría de los bloques ya existen, y MAAT los integra en lugar de reimplementarlos: Semgrep, dependency-cruiser, ArchUnit, OPA, TLC, Lean, Playwright, SARIF, in-toto. Lo nuevo es:

1. **Un contrato orientado a agentes.** Un agente puede preguntar qué reglas aplican, qué falta para terminar una tarea, qué falló y cómo reproducirlo, y recibir respuestas estables y estructuradas.
2. **Evidencia con semántica honesta.** Cada resultado indica el sujeto exacto que evaluó, la herramienta, los supuestos y el tipo de garantía (demostrado, verificado con límites, probado, observado, evaluado por un agente). Una verificación que no pudo ejecutarse nunca cuenta como aprobada.
3. **Gates que el agente no puede debilitar.** La decisión final se ejecuta en un entorno confiable, bajo políticas que el agente no controla.

## Principios

- Primero lo determinista. Un LLM no es evidencia determinista.
- Fail closed en todo requisito obligatorio.
- Una regla documentada no es una regla aplicada: todo lo que pueda convertirse en una verificación, se convierte en una verificación.
- Las capas superiores de la pirámide de confianza nunca reemplazan a las inferiores.
- Local primero, sin infraestructura distribuida hasta que se necesite.
- MAAT se gobierna a sí mismo.

## Primero el bucle interior, después el exterior

Automatizar un proceso que produce código descuidado solo lo amplifica y obliga a gastar más tokens en correcciones. MAAT primero endurece el **bucle interior** (reglas de linting, restricciones de arquitectura, pruebas y evidencia confiable) para un agente y un cambio. Solo cuando ese bucle rechaza los cambios malos de forma fiable tiene sentido el **bucle exterior**: rutinas que orquestan muchos agentes, fuzzing continuo y PRs de corrección abiertos sin intervención humana constante. Toda funcionalidad del bucle exterior debe pasar por los gates del bucle interior, nunca saltárselos.

## Pirámide de confianza

| Nivel | `Assurance` | Determinista |
|---|---|---|
| Prueba formal | `proven` | sí |
| Verificación de modelos acotada | `bounded_checked` | sí |
| Tipos y análisis estático | `static_analysis` | sí |
| Pruebas, incluidas las basadas en propiedades | `tested` | sí |
| Verificación en ejecución | `runtime_observed` | no |
| Evaluación por un agente | `agent_assessed` | no |
| Criterio humano | `human_attested` | no |

## Medir el éxito

- Proporción de PR de agentes fusionados sin correcciones humanas.
- Regresiones de arquitectura que llegan a `main` (meta: cero en reglas obligatorias).
- Tiempo desde que un gate bloquea hasta que el agente lo corrige sin ayuda.
- Costo de adopción: minutos desde `maat init` hasta el primer gate útil.

## Fuera de alcance por ahora

SaaS, panel multiusuario, marketplace de plugins y orquestación distribuida.
