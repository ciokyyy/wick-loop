import { createLibrary, createParser, defineComponent, type DefinedComponent } from '@openuidev/svelte-lang';
import MetricGrid, { schema as metricGridSchema } from './MetricGrid.svelte';
import DataTable, { schema as dataTableSchema } from './DataTable.svelte';
import Callout, { schema as calloutSchema } from './Callout.svelte';
import BarChart, { schema as barChartSchema } from './BarChart.svelte';
import ActionBar, { schema as actionBarSchema } from './ActionBar.svelte';
import Grill, { schema as grillSchema } from './Grill.svelte';
export function createOpenUILibrary(extra: DefinedComponent<any>[] = []) {
  return createLibrary({
    root: 'MetricGrid',
    components: [
      defineComponent({
        name: 'MetricGrid',
        props: metricGridSchema,
        description: 'Responsive grid of KPI metric cards with optional delta pills',
        component: MetricGrid
      }),
      defineComponent({
        name: 'DataTable',
        props: dataTableSchema,
        description: 'Compact tabular data with column headers and numeric alignment',
        component: DataTable
      }),
      defineComponent({
        name: 'Callout',
        props: calloutSchema,
        description: 'Inline info, ok, warn or error callout with icon and accent bar',
        component: Callout
      }),
      defineComponent({
        name: 'BarChart',
        props: barChartSchema,
        description: 'Horizontal bar chart with labels, values and optional percentages',
        component: BarChart
      }),
      defineComponent({
        name: 'ActionBar',
        props: actionBarSchema,
        description: 'Row of safe follow-up action buttons that send a prompt on click',
        component: ActionBar
      }),
      defineComponent({
        name: 'Grill',
        props: grillSchema,
        description: 'Interactive grilling round with one question at a time, recommended option, custom answer, skip and final broader clarification; submits all answers at once',
        component: Grill
      }),
      ...extra
    ]
  });
}

export const openuiLibrary = createOpenUILibrary();

const parser = createParser(openuiLibrary.toJSONSchema(), 'MetricGrid');

export function parseOpenUI(source: string) {
  return parser.parse(source);
}
