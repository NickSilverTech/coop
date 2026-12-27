// Registers Coop page operations as website_* tools for the browser runtime.
import { App } from './page.js'

class SiteActions {
  static registerActions(actions) {
    actions.register(SiteActions.getHubStateAction())
    actions.register(SiteActions.refreshProbesAction())
    actions.register(SiteActions.connectSnippetAction())
    actions.register(SiteActions.setPersonaAction())
    actions.register(SiteActions.runDemoGateAction())
  }

  static getHubStateAction() {
    return {
      name: 'get_hub_state',
      description:
        'Read Coop hub facts on this page: endpoints, skills, connect kinds, what the hub owns vs does not own, limits, docs links, and the latest probe results if any. Call before answering about Coop architecture or status.',
      effect: 'read',
      inputSchema: {
        type: 'object',
        properties: {},
        additionalProperties: false,
      },
      execute: SiteActions.getHubState,
    }
  }

  static getHubState() {
    return App.page.getState()
  }

  static refreshProbesAction() {
    return {
      name: 'refresh_probes',
      description:
        'Fetch live GET /health and GET /ready from the published Coop gateway URL and store the results on this page. Call when the visitor asks whether Coop is up. Returns updated hub state including lastProbes.',
      effect: 'write',
      inputSchema: {
        type: 'object',
        properties: {},
        additionalProperties: false,
      },
      execute: SiteActions.refreshProbes,
    }
  }

  static refreshProbes() {
    return App.page.refreshProbes()
  }

  static connectSnippetAction() {
    return {
      name: 'connect_snippet',
      description:
        'Return a curl example for POST /agents/connect for one kind: agents_http, mas, mcp, or peer. Does not call the gateway. Use after website_get_hub_state when the visitor asks how to register an adapter.',
      effect: 'read',
      inputSchema: {
        type: 'object',
        additionalProperties: false,
        required: ['kind'],
        properties: {
          kind: {
            type: 'string',
            enum: ['agents_http', 'mas', 'mcp', 'peer'],
            description: 'Adapter kind to illustrate.',
          },
        },
      },
      execute: SiteActions.connectSnippet,
    }
  }

  static connectSnippet(args) {
    return App.page.connectSnippet(args.kind)
  }

  static setPersonaAction() {
    return {
      name: 'set_persona',
      description:
        'Switch the synthetic demo persona between requester (Operator) and approver (Reviewer) so one judge can test both sides of a two-role HITL flow.',
      effect: 'write',
      inputSchema: {
        type: 'object',
        additionalProperties: false,
        required: ['role'],
        properties: {
          role: {
            type: 'string',
            enum: ['requester', 'approver'],
            description: 'Persona role to activate.',
          },
        },
      },
      execute: SiteActions.setPersona,
    }
  }

  static setPersona(args) {
    return App.page.setPersona(args.role)
  }

  static runDemoGateAction() {
    return {
      name: 'run_demo_gate',
      description:
        'Run a synthetic two-role HITL step on this page (start_draft as requester, or approve/changes/reject as approver). Uses synthetic data only.',
      effect: 'write',
      inputSchema: {
        type: 'object',
        additionalProperties: false,
        required: ['action'],
        properties: {
          action: {
            type: 'string',
            enum: ['start_draft', 'approve', 'changes', 'reject'],
            description: 'Synthetic gate action to perform.',
          },
          comment: {
            type: 'string',
            description: 'Optional review comment when requesting changes.',
          },
        },
      },
      execute: SiteActions.runDemoGate,
    }
  }

  static runDemoGate(args) {
    return App.page.runDemoGate(args.action, args.comment)
  }
}

export const registerActions = SiteActions.registerActions
